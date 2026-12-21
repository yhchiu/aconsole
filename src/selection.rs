use super::*;
use alacritty_terminal::{
    index::{Column, Line, Point, Side},
    selection::{Selection, SelectionRange, SelectionType},
};
pub fn range(s: &Screen) -> Option<SelectionRange> {
    s.term.selection.as_ref()?.to_range(&s.term)
}
impl App {
    pub fn point(&self) -> Point {
        let (x, y) = self.coords();
        Point::new(
            Line(y as i32 - 1 - self.active().screen.term.grid().display_offset() as i32),
            Column(x as usize - 1),
        )
    }
    fn side(&self, point: Point) -> Side {
        // Compare with the clamped cell's midpoint so padding stays on the outer side.
        let left = self.margins().0 + point.column.0 as u32 * self.cell.0;
        if self.pointer.0 < left + self.cell.0 / 2 {
            Side::Left
        } else {
            Side::Right
        }
    }
    pub fn select(&mut self) {
        self.tab().screen.selected_all = false;
        let p = self.point();
        let count = if let Some((at, t, n)) = self.clicks
            && p == at
            && t.elapsed() < Duration::from_millis(450)
        {
            n % 3 + 1
        } else {
            1
        };
        self.clicks = Some((p, Instant::now(), count));
        let ty = match count {
            _ if self.mods.control_key() && self.mods.alt_key() => SelectionType::Block,
            2 => SelectionType::Semantic,
            3 => SelectionType::Lines,
            _ => SelectionType::Simple,
        };
        self.tab().screen.term.selection = Some(Selection::new(ty, p, self.side(p)));
        self.selecting = true;
        self.dirty = true;
    }
    pub fn extend(&mut self) {
        let p = self.point();
        let side = self.side(p);
        if let Some(s) = &mut self.tab().screen.term.selection {
            s.update(p, side);
            self.dirty = true
        }
    }
}
#[test]
fn whole() {
    for w in [40, 80, 120] {
        let mut s = Screen::new(Size(w, 8), 100, String::new());
        s.feed(&[b'a'; 161]);
        let p = Point::new(Line(1), Column(0));
        s.term.selection = Some(Selection::new(SelectionType::Lines, p, Side::Left));
        let r = range(&s).unwrap();
        assert_eq!(r.start.line, Line(0));
        assert_eq!(r.end.line, Line(160 / w as i32));
    }
}
use alacritty_terminal::grid::{Dimensions, Scroll};
impl App {
    pub fn scroll(&mut self, n: i32) {
        self.tab().screen.term.scroll_display(Scroll::Delta(n));
        self.dirty = true
    }
    pub fn scroll_tick(&mut self, next: &mut Option<Instant>) {
        if !self.selecting || self.tabs.is_empty() {
            return;
        }
        let y = self.margins().1;
        let dir = if self.pointer.1 <= y {
            1
        } else if self.pointer.1 + 1 >= y + self.size.1 as u32 * self.cell.1 {
            -1
        } else {
            return;
        };
        if Instant::now() >= self.scroll_time {
            self.scroll(dir);
            self.extend();
            self.scroll_time = Instant::now() + Duration::from_millis(45)
        }
        *next = Some(self.scroll_time);
    }
    pub fn track(&self) -> Option<bar::Rect> {
        let mode = &self.c.scrolling.show_scrollbar;
        let g = self.active().screen.term.grid();
        if mode == "never" || mode == "auto" && g.history_size() == 0 {
            return None;
        }
        let (x, y, _, _) = self.margins();
        // The track sits in the right padding, clear of the last column.
        Some(bar::Rect(
            x + self.cell.0 * self.size.0 as u32 + self.px(2.),
            y,
            self.px(6.).max(3),
            self.cell.1 * self.size.1 as u32,
        ))
    }
    pub fn scrub(&mut self) {
        if let Some(bar::Rect(_, y, _, h)) = self.track() {
            let g = self.active().screen.term.grid();
            let frac = 1. - self.pointer.1.saturating_sub(y).min(h) as f64 / h as f64;
            self.scroll((frac * g.history_size() as f64) as i32 - g.display_offset() as i32)
        }
    }
    pub fn draw_scroll(&self, c: &mut Canvas) {
        if let Some(bar::Rect(x, y, w, h)) = self.track() {
            let g = self.active().screen.term.grid();
            let height = (h as usize * g.screen_lines() / g.total_lines())
                .max(8)
                .min(h as usize);
            let top = (g.history_size() - g.display_offset()) * (h as usize - height)
                / g.history_size().max(1);
            let th = self.theme();
            let over = bar::Rect(x.saturating_sub(w), y, 3 * w, h).contains(self.pointer);
            if over || self.scrubbing {
                c.round(x, y, w, h, w / 2, th.bar)
            }
            c.round(
                x,
                y + top as u32,
                w,
                height as u32,
                w / 2,
                if over || self.scrubbing {
                    th.muted
                } else {
                    th.faint
                },
            )
        }
    }
}
#[test]
fn history() {
    let mut s = Screen::new(Size(80, 3), 100, String::new());
    s.feed(b"a\r\nb\r\nc\r\nd");
    s.term.scroll_display(Scroll::Top);
    s.feed(b"\r\ne");
    assert_eq!(s.term.grid().display_offset(), 2);
    s.term.grid_mut().clear_history();
    assert_eq!(s.term.grid().history_size(), 0);
}
pub fn screen_range(s: &Screen) -> SelectionRange {
    let g = s.term.grid();
    let start = Line(-(g.display_offset() as i32));
    SelectionRange::new(
        Point::new(start, Column(0)),
        Point::new(start + g.screen_lines() - 1usize, g.last_column()),
        false,
    )
}
pub fn all(s: &mut Screen) {
    let g = s.term.grid();
    let mut sel = Selection::new(
        SelectionType::Simple,
        Point::new(g.topmost_line(), Column(0)),
        Side::Left,
    );
    sel.update(
        Point::new(g.bottommost_line(), g.last_column()),
        Side::Right,
    );
    s.selected_all = true;
    s.term.selection = Some(sel)
}
#[test]
fn visible() {
    let mut s = Screen::new(Size(20, 2), 20, String::new());
    s.feed(b"a\r\nb\r\nc\r\nd");
    s.term.scroll_display(Scroll::Delta(1));
    all(&mut s);
    assert_eq!(range(&s).unwrap().start.line, Line(-2));
    let mut e = copy::Encoder::new("plain", Config::safe().colors);
    e.add(&s, screen_range(&s), true).unwrap();
    assert_eq!(e.finish().unwrap().text, "b\nc");
}

#[cfg(all(test, target_os = "linux"))]
#[test]
fn drag_tracks_grid_midpoints_in_both_directions_and_clamps_in_padding() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::fixture(dir.path().join("config.toml"), "exec cat");
    for (size, dpi, tabs) in [(14., 1., "top"), (12., 1., "top"), (14., 1.25, "left")] {
        app.c.font.size = size;
        app.c.tabs.position = tabs.into();
        app.scale(dpi);
        let (x, y, _, _) = app.margins();
        let width = app.cell.0;
        let right = x + width * app.size.0 as u32;
        for block in [false, true] {
            app.mods = if block {
                Mods::CONTROL | Mods::ALT
            } else {
                Mods::empty()
            };
            app.clicks = None;
            app.pointer = (x + 5 * width, y);
            app.select();
            for px in (0..=right + width).chain((0..=right + width).rev()) {
                app.pointer.0 = px;
                app.extend();
                let offset = px.clamp(x, right) - x;
                let end = ((offset + width.div_ceil(2)) / width) as usize;
                let expected = (end != 5).then(|| (end.min(5), end.max(5), block));
                let actual = range(&app.active().screen)
                    .map(|r| (r.start.column.0, r.end.column.0 + 1, r.is_block));
                assert_eq!(actual, expected, "x={px} width={width} tabs={tabs}");
            }
        }
    }
}
