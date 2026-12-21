use super::*;
use alacritty_terminal::{
    index::{Column, Line, Point, Side},
    selection::{Selection, SelectionRange, SelectionType},
};
pub fn range(s: &Screen) -> Option<SelectionRange> {
    s.term.selection.as_ref()?.to_range(&s.term)
}
// Pin the opposite edge even when the original drag ran backwards.
// A rectangle can grow horizontally and vertically in different directions.
fn expanded(ty: SelectionType, r: SelectionRange, mut point: Point, mut side: Side) -> Selection {
    let (anchor, anchor_side) = if r.is_block {
        let line = if point.line < r.start.line {
            r.end.line
        } else {
            point.line = point.line.max(r.end.line);
            r.start.line
        };
        if point.column < r.start.column {
            (Point::new(line, r.end.column), Side::Right)
        } else {
            if point.column <= r.end.column {
                point.column = r.end.column;
                side = Side::Right;
            }
            (Point::new(line, r.start.column), Side::Left)
        }
    } else if point < r.start {
        (r.end, Side::Right)
    } else {
        (r.start, Side::Left)
    };
    let mut selection = Selection::new(ty, anchor, anchor_side);
    selection.update(point, side);
    selection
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
        let p = self.point();
        let side = self.side(p);
        self.selecting = true;
        let screen = &mut self.tabs[self.index].screen;
        screen.selected_all = false;
        if self.mods == Mods::SHIFT
            && let Some(selection) = &screen.term.selection
            && let Some(r) = selection.to_range(&screen.term)
        {
            self.clicks = None;
            if !r.contains(p) {
                screen.term.selection = Some(expanded(selection.ty, r, p, side));
                self.dirty = true;
            }
            return;
        }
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
        screen.term.selection = Some(Selection::new(ty, p, side));
        self.dirty = true;
    }
    pub fn extend(&mut self) {
        let p = self.point();
        let side = self.side(p);
        let screen = &mut self.tabs[self.index].screen;
        if let Some(s) = &mut screen.term.selection {
            // Keep the exact anchor for copying and future motion. Adjacent
            // half-cells and different points in a word can paint the same range.
            let previous = s.clone();
            s.update(p, side);
            if !self.dirty && previous != *s {
                self.dirty = previous.to_range(&screen.term) != range(screen);
            }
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
        if let Some(track @ bar::Rect(x, y, w, h)) = self.track() {
            let g = self.active().screen.term.grid();
            let height = (h as usize * g.screen_lines() / g.total_lines())
                .max(8)
                .min(h as usize);
            let top = (g.history_size() - g.display_offset()) * (h as usize - height)
                / g.history_size().max(1);
            let th = self.theme();
            let over = scroll_hover_area(track).contains(self.pointer);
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
pub fn scroll_hover_area(bar::Rect(x, y, w, h): bar::Rect) -> bar::Rect {
    bar::Rect(x.saturating_sub(w), y, 3 * w, h)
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
            let mut previous = None;
            for px in (0..=right + width).chain((0..=right + width).rev()) {
                app.dirty = false;
                app.pointer.0 = px;
                app.extend();
                let offset = px.clamp(x, right) - x;
                let end = ((offset + width.div_ceil(2)) / width) as usize;
                let expected = (end != 5).then(|| (end.min(5), end.max(5), block));
                let actual = range(&app.active().screen)
                    .map(|r| (r.start.column.0, r.end.column.0 + 1, r.is_block));
                assert_eq!(actual, expected, "x={px} width={width} tabs={tabs}");
                assert_eq!(app.dirty, previous != actual);
                previous = actual;
            }
        }
    }
}

#[cfg(all(test, target_os = "linux"))]
#[test]
fn redraw_only_when_drag_changes_the_range_or_an_overlay() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::fixture(dir.path().join("config.toml"), "exec cat");
    app.c.scrolling.show_scrollbar = "always".into();
    let (x, y, _, _) = app.margins();
    let w = app.cell.0;
    let y = y + 1;
    app.pointer = (x, y);
    app.select();
    app.move_pointer((x + w, y));
    app.dirty = false;
    app.move_pointer((x + w + 1, y));
    app.move_pointer((x + w - 1, y));
    assert!(!app.dirty);
    app.move_pointer((x + w / 2 - 1, y));
    assert!(app.dirty && range(&app.active().screen).is_none());
    app.move_pointer((x, y));
    assert!(app.dirty, "must preserve pending redraws");

    let right = x + w * app.size.0 as u32;
    app.move_pointer((right - w / 2, y));
    app.dirty = false;
    app.move_pointer((right, y));
    assert!(app.dirty, "scrollbar hover changed at the last cell");
    app.dirty = false;
    app.move_pointer((right + 1, y));
    assert!(!app.dirty);
    app.hover = Some("https://example.example".into());
    app.move_pointer((right + 2, y));
    assert!(app.dirty, "link tooltip follows the pointer");
}

#[cfg(all(test, target_os = "linux"))]
#[test]
fn word_and_line_drags_compare_expanded_ranges_and_preserve_scroll_redraws() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::fixture(dir.path().join("config.toml"), "exec cat");
    app.tab().screen.feed(&[b'\n'; 24]);
    app.tab().screen.feed(b"\x1b[Hone two\r\nthree");
    let (x, y, _, _) = app.margins();
    let (w, h) = app.cell;
    for ty in [SelectionType::Semantic, SelectionType::Lines] {
        app.pointer = (x, y + 1);
        app.select();
        app.tab().screen.term.selection.as_mut().unwrap().ty = ty;
        app.dirty = false;
        app.move_pointer((x + w, y + 1));
        assert!(!app.dirty);
        app.move_pointer((x + 4 * w, y + 1));
        assert_eq!(app.dirty, ty == SelectionType::Semantic);
        app.dirty = false;
        app.move_pointer((x + 4 * w, y + h));
        assert!(app.dirty);
    }
    app.move_pointer((x, y));
    app.dirty = false;
    app.scroll_time = Instant::now();
    app.scroll_tick(&mut None);
    assert_eq!(app.active().screen.term.grid().display_offset(), 1);
    assert_eq!(range(&app.active().screen).unwrap().start.line, Line(-1));
    assert!(app.dirty);
}

#[cfg(all(test, target_os = "linux"))]
#[test]
fn shift_click_grows_a_reverse_selection_and_can_continue_dragging() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::fixture(dir.path().join("config.toml"), "exec cat");
    app.c.clipboard.copy_on_select = false;
    let (x, y, _, _) = app.margins();
    let (w, h) = app.cell;
    let at = |col: u32, row: u32| (x + col * w + 1, y + row * h + 1);
    let point = |col, row| Point::new(Line(row), Column(col));
    app.pointer = at(6, 2);
    app.select();
    app.move_pointer(at(2, 2));
    app.click(MouseButton::Left, false);

    app.mods = Mods::SHIFT;
    for (col, row, start, end) in [
        (8, 2, point(2, 2), point(7, 2)),
        (1, 1, point(1, 1), point(7, 2)),
        (4, 2, point(1, 1), point(7, 2)),
    ] {
        app.pointer = at(col, row);
        app.select();
        app.click(MouseButton::Left, false);
        assert_eq!(
            range(&app.active().screen),
            Some(SelectionRange::new(start, end, false))
        );
        assert!(!app.selecting && app.clicks.is_none());
    }
    app.pointer = at(9, 2);
    app.select();
    app.mods = Mods::empty();
    app.move_pointer(at(4, 3));
    app.click(MouseButton::Left, false);
    let r = range(&app.active().screen).unwrap();
    assert_eq!((r.start, r.end), (point(1, 1), point(3, 3)));

    // A plain click starts over, even at the last Shift-click location.
    app.pointer = at(9, 2);
    app.select();
    assert!(range(&app.active().screen).is_none());
}

#[test]
fn expanding_keeps_word_line_and_block_boundaries() {
    let mut s = Screen::new(Size(20, 5), 20, " ".into());
    s.feed(b"one two three\r\nfour five");
    let p = |col, row| Point::new(Line(row), Column(col));
    let word = SelectionRange::new(p(4, 0), p(6, 0), false);
    let sel = expanded(SelectionType::Semantic, word, p(9, 0), Side::Left);
    assert_eq!(sel.to_range(&s.term).unwrap().end, p(12, 0));
    let line = SelectionRange::new(p(0, 1), p(19, 1), false);
    let sel = expanded(SelectionType::Lines, line, p(8, 0), Side::Right);
    assert_eq!(sel.to_range(&s.term).unwrap().start, p(0, 0));

    let block = SelectionRange::new(p(3, 1), p(6, 3), true);
    for (click, start, end) in [
        (p(1, 2), p(1, 1), p(6, 3)),
        (p(5, 0), p(3, 0), p(6, 3)),
        (p(9, 4), p(3, 1), p(8, 4)),
        (p(1, 4), p(1, 1), p(6, 4)),
    ] {
        let sel = expanded(SelectionType::Block, block, click, Side::Left);
        assert_eq!(
            sel.to_range(&s.term),
            Some(SelectionRange::new(start, end, true))
        );
    }
}
