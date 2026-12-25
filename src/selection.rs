use super::*;
use alacritty_terminal::{
    index::{Column, Line, Point, Side},
    selection::{Selection, SelectionRange, SelectionType},
};

pub enum Drag {
    // Shift, word, line and block selections keep their existing anchor.
    Extend,
    Linear {
        press: (u32, u32),
        // None until the drag starts. The anchor then follows the text as
        // the terminal scrolls, on either the left or right of the range.
        anchor: Option<Side>,
    },
}

pub fn range(s: &Screen) -> Option<SelectionRange> {
    selected_range(s, s.term.selection.as_ref()?)
}

// Keep the drag anchors exact, but compare and paint complete characters.
// A rectangle needs different edges on rows with different character widths.
fn selected_range(s: &Screen, selection: &Selection) -> Option<SelectionRange> {
    let mut r = selection.to_range(&s.term)?;
    if !r.is_block {
        r.start = s.character_start(r.start);
        r.end = last_column(s, r.end);
    }
    Some(r)
}

fn last_column(screen: &Screen, mut p: Point) -> Point {
    if screen.wide_at(p) {
        p.column += 1;
    }
    p
}

pub fn contains(s: &Screen, r: SelectionRange, p: Point) -> bool {
    if r.contains(p) {
        return true;
    }
    if !r.is_block || !(r.start.line..=r.end.line).contains(&p.line) {
        return false;
    }
    (p.column + 1 == r.start.column && s.wide_at(p))
        || (p.column == r.end.column + 1 && s.wide_at(Point::new(p.line, r.end.column)))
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

fn linear_drag(
    screen: &Screen,
    anchor: &mut Option<Side>,
    point: Point,
    x: u32,
    cw: u32,
    at_press: bool,
) -> Option<Selection> {
    // Read the anchor from the live selection, including when both ends
    // coincide. A saved grid point would go stale as PTY output scrolls.
    let mut previous = screen.term.selection.clone()?;
    previous.include_all();
    let bounds = previous.to_range(&screen.term)?;
    let start = screen.character_start(if *anchor == Some(Side::Right) {
        bounds.end
    } else {
        bounds.start
    });
    let end = screen.character_start(point);
    let backwards = end < start;
    let (origin, side) = if backwards {
        (last_column(screen, start), Side::Right)
    } else {
        (start, Side::Left)
    };
    *anchor = Some(side);
    let mut selection = Selection::new(SelectionType::Simple, origin, side);
    if at_press {
        return Some(selection);
    }

    // Compare twice the pixel offset to the full character width. A tie
    // stays outside the selection in either direction.
    let last = last_column(screen, end);
    let width = if end == last { cw } else { 2 * cw };
    let twice_offset = x.saturating_sub(end.column.0 as u32 * cw).saturating_mul(2);
    if end == start || twice_offset > width || (backwards && twice_offset == width) {
        selection.update(last, Side::Right);
    } else {
        selection.update(end, Side::Left);
    }
    Some(selection)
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
        self.selecting = Some(Drag::Extend);
        let screen = &mut self.tabs[self.index].screen;
        screen.selected_all = false;
        if self.mods == Mods::SHIFT
            && let Some(selection) = &screen.term.selection
            && let Some(r) = selected_range(screen, selection)
        {
            self.clicks = None;
            if !contains(screen, r, p) {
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
        if ty == SelectionType::Simple {
            self.selecting = Some(Drag::Linear {
                press: self.pointer,
                anchor: None,
            });
        }
        self.dirty |=
            !matches!(ty, SelectionType::Simple | SelectionType::Block) || range(screen).is_some();
        screen.term.selection = Some(Selection::new(ty, p, side));
    }
    // Keep an active drag and the explicit Select All command independent
    // of a completed mouse selection. Clearing it never changes the clipboard.
    pub fn clear_mouse_selection(&mut self) {
        if self.selecting.is_none()
            && !self.active().screen.selected_all
            && self.tab().screen.term.selection.take().is_some()
        {
            self.clicks = None;
            self.dirty = true;
        }
    }
    pub fn stop_selecting(&mut self) -> bool {
        if self.selecting.take().is_none() {
            return false;
        }
        if let Some(tab) = self.tabs.get_mut(self.index) {
            let selection = &mut tab.screen.term.selection;
            if selection.as_ref().is_some_and(Selection::is_empty) {
                *selection = None;
            }
        }
        true
    }
    pub fn extend(&mut self) {
        let p = self.point();
        let screen = &self.tabs[self.index].screen;
        let Some(previous) = &screen.term.selection else {
            self.selecting = None;
            return;
        };
        let left = self.margins().0;
        let next = match &mut self.selecting {
            Some(Drag::Linear { press, anchor }) => {
                if anchor.is_none() {
                    let dx = f64::from(self.pointer.0.abs_diff(press.0));
                    let dy = f64::from(self.pointer.1.abs_diff(press.1));
                    if dx * dx + dy * dy < (f64::from(self.cell.0) / 4.).powi(2) {
                        return;
                    }
                    // A drag must not count as the first click of a double-click.
                    self.clicks = None;
                }
                linear_drag(
                    screen,
                    anchor,
                    p,
                    self.pointer.0.saturating_sub(left),
                    self.cell.0,
                    self.pointer == *press,
                )
            }
            Some(Drag::Extend) => {
                let mut next = previous.clone();
                next.update(p, self.side(p));
                Some(next)
            }
            None => return,
        };
        if !self.dirty && Some(previous) != next.as_ref() {
            self.dirty = range(screen) != next.as_ref().and_then(|s| selected_range(screen, s));
        }
        self.tabs[self.index].screen.term.selection = next;
    }
}

#[test]
fn dragging_across_either_half_highlights_and_copies_the_whole_character() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::fixture(dir.path().join("config.toml"), "exit 0");
    app.cursor_on = false;
    let (x, y, w, h) = app.margins();
    let (cw, ch) = app.cell;
    app.extent = PhysicalSize::new(w + 80 * cw, h + 24 * ch);
    let mut pixels = vec![0; (app.extent.width * app.extent.height * 4) as usize];
    let at = |col, line| (x + col * cw, y + line * ch);
    app.tab().screen.feed("A中文B\r\nabcdef".as_bytes());
    let colors = app.c.colors;
    for (start, end, block, text, first, second) in [
        (2, 3, false, "中", 1..3, 0..0),
        (2, 1, false, "中", 1..3, 0..0),
        (2, 4, false, "中", 1..3, 0..0),
        (4, 2, false, "文", 3..5, 0..0),
        (2, 5, false, "中文", 1..5, 0..0),
        (4, 1, false, "中文", 1..5, 0..0),
        (2, 4, true, "中文\ncd", 1..5, 2..4),
    ] {
        app.mods = if block {
            Mods::CONTROL | Mods::ALT
        } else {
            Mods::empty()
        };
        app.clicks = None;
        app.pointer = at(start, 0);
        app.select();
        app.move_pointer(at(end, u32::from(block)));
        let out = copy::capture(&mut app.tab().screen, "copy", "plain", colors).unwrap();
        assert_eq!(out.text, text);
        for bgra in [false, true] {
            app.paint(&mut pixels, bgra);
            for (row, selected) in [(0, &first), (1, &second)] {
                for col in 0..6 {
                    let (px, py) = at(col, row);
                    let i = ((py * app.extent.width + px) * 4) as usize;
                    let mut expected = if selected.contains(&col) {
                        colors.selection
                    } else {
                        colors.background
                    };
                    if bgra {
                        expected.reverse();
                    }
                    assert_eq!(pixels[i..i + 3], expected, "{text} row={row} col={col}");
                }
            }
        }
    }
}

#[test]
fn dragging_within_a_wide_character_preserves_the_anchor_and_skips_repainting() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::fixture(dir.path().join("config.toml"), "exit 0");
    app.tab().screen.feed("A中B".as_bytes());
    let (x, y, _, _) = app.margins();
    let cw = app.cell.0;
    let at = |col| (x + col * cw, y + 1);
    app.pointer = at(2);
    app.select();
    app.move_pointer(at(3));
    app.dirty = false;
    app.move_pointer(at(1));
    assert!(!app.dirty);
    app.move_pointer(at(2));
    assert!(app.dirty && range(&app.active().screen).is_none());
    app.dirty = false;
    app.move_pointer((x + 2 * cw + 1, y + 1));
    assert!(app.dirty && range(&app.active().screen).is_some());
    app.move_pointer(at(2));
    app.click(MouseButton::Left, false);
    assert!(app.active().screen.term.selection.is_none());
}

#[test]
fn drag_threshold_uses_distance_from_press_and_does_not_start_scrolling() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::fixture(dir.path().join("config.toml"), "exit 0");
    app.cell.0 = 12;
    let (x, y, _, _) = app.margins();
    app.pointer = (x + 5, y);
    app.select();
    app.dirty = false;
    app.move_pointer((x + 7, y + 2));
    app.move_pointer((x + 3, y));
    let mut next = None;
    app.scroll_tick(&mut next);
    assert!(next.is_none() && !app.dirty && range(&app.active().screen).is_none());
    app.click(MouseButton::Left, false);
    assert!(app.active().screen.term.selection.is_none());

    for (dx, dy) in [(3, 0), (0, 3), (2, 3)] {
        app.clicks = None;
        app.pointer = (x + 11, y + 1);
        app.select();
        app.move_pointer((x + 11 + dx, y + 1 + dy));
        let r = range(&app.active().screen).unwrap();
        assert_eq!((r.start.column, r.end.column), (Column(0), Column(0)));
    }
}

#[test]
fn linear_drag_includes_the_pressed_character_and_crosses_whole_midpoints() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::fixture(dir.path().join("config.toml"), "exit 0");
    app.tab().screen.feed("A中B文C".as_bytes());
    let (x, y, _, _) = app.margins();
    let w = app.cell.0;
    let colors = app.c.colors;
    // Sweep every press pixel on a narrow and a wide character, then reverse.
    for press in w..4 * w {
        app.clicks = None;
        app.pointer = (x + press, y + 1);
        app.select();
        let on_b = press >= 3 * w;
        for (to, expected) in [
            (7 * w, if on_b { "B文C" } else { "中B文C" }),
            (5 * w + 1, if on_b { "B文" } else { "中B文" }),
            (5 * w, if on_b { "B" } else { "中B" }),
            (w / 2, if on_b { "中B" } else { "中" }),
            (w / 2 - 1, if on_b { "A中B" } else { "A中" }),
            (2 * w - 1, if on_b { "中B" } else { "中" }),
            (2 * w, if on_b { "B" } else { "中" }),
            (3 * w + w / 2, if on_b { "B" } else { "中" }),
            (3 * w + w / 2 + 1, if on_b { "B" } else { "中B" }),
        ] {
            app.move_pointer((x + to, y + 1));
            if to == press {
                assert!(range(&app.active().screen).is_none());
            } else {
                let out = copy::capture(&mut app.tab().screen, "copy", "plain", colors).unwrap();
                assert_eq!(out.text, expected, "press={press} to={to}");
            }
        }
    }
}

#[test]
fn drag_direction_follows_row_order_across_hard_and_soft_wraps() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::fixture(dir.path().join("config.toml"), "exit 0");
    let (x, y, _, _) = app.margins();
    let (w, h) = app.cell;
    let colors = app.c.colors;
    app.tab().screen.feed("abc中x\r\nAB文C\r\n中de".as_bytes());
    app.pointer = (x + 3 * w, y + h + 1);
    app.select();
    for (px, row, text) in [
        (w, 2, "文C"),
        (w + 1, 2, "文C\n中"),
        (4 * w, 0, "x\nAB文"),
        (4 * w - 1, 0, "中x\nAB文"),
        (3 * w + 1, 1, "文"),
    ] {
        app.move_pointer((x + px, y + row * h + 1));
        let out = copy::capture(&mut app.tab().screen, "copy", "plain", colors).unwrap();
        assert_eq!(out.text, text);
    }
    app.tab().screen.feed("\x1b[4;79H字a".as_bytes());
    app.pointer = (x + 79 * w, y + 3 * h + 1);
    app.select();
    app.move_pointer((x + w, y + 4 * h + 1));
    let out = copy::capture(&mut app.tab().screen, "copy", "plain", colors).unwrap();
    assert_eq!(out.text, "字a");
}

#[test]
fn linear_anchor_follows_output_and_cannot_reappear_after_cancellation() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::fixture(dir.path().join("config.toml"), "exit 0");
    let (x, y, _, _) = app.margins();
    let w = app.cell.0;
    app.tab().screen.feed("A中B\r\nxyz".as_bytes());
    app.pointer = (x + 3 * w - 1, y + 1);
    app.select();
    app.move_pointer((x, y + 1));
    app.tab().screen.feed(b"\x1b[24;1H\n");
    app.move_pointer((x + w, y + 1));
    let colors = app.c.colors;
    let out = copy::capture(&mut app.tab().screen, "copy", "plain", colors).unwrap();
    assert_eq!(out.text, "中B\nx");
    app.move_pointer((x, y));
    app.scroll_time = Instant::now();
    app.scroll_tick(&mut None);
    let out = copy::capture(&mut app.tab().screen, "copy", "plain", colors).unwrap();
    assert_eq!(out.text, "A中");
    app.key("escape", "");
    app.move_pointer((x + w, y + 1));
    assert!(app.selecting.is_none() && range(&app.active().screen).is_none());
}

#[test]
fn output_between_press_motion_and_release_preserves_the_selected_text() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::fixture(dir.path().join("config.toml"), "exit 0");
    app.c.clipboard.copy_on_select = false;
    let (x, y, _, _) = app.margins();
    let (w, h) = app.cell;
    let at = |col, row| (x + col * w + 1, y + row * h + 1);
    let rows: Vec<_> = (0..28).map(|i| format!("{i:02}中")).collect();
    let colors = app.c.colors;
    for reverse in [false, true] {
        app.tab().screen = Screen::new(Size(80, 24), 4, String::new());
        app.tab().screen.feed(rows[..24].join("\r\n").as_bytes());
        app.mods = Mods::empty();
        app.pointer = if reverse { at(3, 10) } else { at(0, 6) };
        app.select();
        app.tab().screen.feed("\r\n24中\r\n25中".as_bytes());
        app.move_pointer(if reverse { at(0, 4) } else { at(4, 8) });
        app.tab().screen.feed("\r\n26中".as_bytes());
        let expected = SelectionRange::new(
            Point::new(Line(3), Column(0)),
            Point::new(Line(7), Column(3)),
            false,
        );
        assert_eq!(range(&app.active().screen), Some(expected));
        app.click(MouseButton::Left, false);
        assert_eq!(range(&app.active().screen), Some(expected));
        let out = copy::capture(&mut app.tab().screen, "copy", "plain", colors).unwrap();
        assert_eq!(out.text, rows[6..=10].join("\n"));

        app.mods = Mods::SHIFT;
        app.pointer = at(4, 9);
        app.select();
        app.tab().screen.feed("\r\n27中".as_bytes());
        app.click(MouseButton::Left, false);
        let out = copy::capture(&mut app.tab().screen, "copy", "plain", colors).unwrap();
        assert_eq!(out.text, rows[6..=12].join("\n"));
    }
}

#[test]
fn an_evicted_drag_cannot_select_the_replacement_row() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::fixture(dir.path().join("config.toml"), "exit 0");
    app.c.clipboard.copy_on_select = false;
    let (x, y, _, _) = app.margins();
    let (w, h) = app.cell;
    app.tab().screen = Screen::new(Size(80, 24), 2, String::new());
    for i in 0..24 {
        app.tab().screen.feed(format!("{i:02}\r\n").as_bytes());
    }
    app.pointer = (x, y + 1);
    app.select();
    app.move_pointer((x + 2 * w, y + 5 * h));
    app.tab().screen.feed(b"24\r\n25\r\n");
    assert_eq!(range(&app.active().screen).unwrap().start.line, Line(-2));
    app.tab().screen.feed(b"26\r\n");
    assert!(range(&app.active().screen).is_none());
    app.move_pointer((x + 2 * w, y + 7 * h));
    app.click(MouseButton::Left, false);
    assert!(app.selecting.is_none() && range(&app.active().screen).is_none());
}

#[test]
fn shrinking_history_invalidates_only_selections_that_lost_text() {
    let mut screen = Screen::new(Size(10, 2), 4, String::new());
    screen.feed(b"00\r\n01\r\n02\r\n03\r\n04");
    let mut budget = Budget::default();
    let p = |row| Point::new(Line(row), Column(0));
    let mut sel = Selection::new(SelectionType::Simple, p(0), Side::Right);
    sel.update(p(-2), Side::Left);
    screen.term.selection = Some(sel);
    budget.sync(&mut screen, 1, MIB, 2);
    assert_eq!(range(&screen).unwrap().start, p(-2));
    budget.sync(&mut screen, 2, MIB, 1);
    assert!(range(&screen).is_none());
}

#[test]
fn shared_scrollback_eviction_keeps_a_drag_until_its_first_row_is_lost() {
    let mut screen = Screen::new(Size(10, 2), 4, String::new());
    screen.feed(b"00\r\n01\r\n02\r\n03\r\n04");
    let mut budget = Budget::default();
    budget.sync(&mut screen, 1, MIB, 4);
    let row_bytes = budget.used / 3;
    let p = |row| Point::new(Line(row), Column(0));
    let mut sel = Selection::new(SelectionType::Simple, p(-2), Side::Left);
    sel.update(p(0), Side::Right);
    screen.term.selection = Some(sel);
    history::shared(vec![(&mut budget, &mut screen)], 2 * row_bytes);
    assert_eq!(range(&screen).unwrap().start, p(-2));
    history::shared(vec![(&mut budget, &mut screen)], row_bytes);
    assert!(range(&screen).is_none());
}

#[test]
fn switching_tabs_stops_drag_scroll_before_mouse_release() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::fixture(dir.path().join("config.toml"), "exit 0");
    let mut other = App::fixture(dir.path().join("other.toml"), "exit 0");
    app.tabs.push(other.tabs.pop().unwrap());
    app.tab().screen.feed(&[b'\n'; 40]);
    let (x, y, _, _) = app.margins();
    app.pointer = (x, y + app.cell.1 * 4);
    app.select();
    app.move_pointer((x, y));
    app.activate(1);
    let mut next = None;
    app.scroll_tick(&mut next);
    app.click(MouseButton::Left, false);
    assert!(next.is_none() && app.selecting.is_none());
    assert!(range(&app.active().screen).is_none());
    app.activate(0);
    app.scroll_tick(&mut next);
    assert!(next.is_none());
    assert_eq!(app.active().screen.term.grid().display_offset(), 0);
}

#[test]
fn wide_selection_edges_can_span_scrollback_and_the_last_column() {
    let mut s = Screen::new(Size(4, 2), 10, String::new());
    s.feed("ab中\r\n文cd\r\n".as_bytes());
    let point = |line, col| Point::new(Line(line), Column(col));
    let mut sel = Selection::new(SelectionType::Simple, point(-1, 3), Side::Left);
    sel.update(point(0, 0), Side::Right);
    s.term.selection = Some(sel);
    let r = range(&s).unwrap();
    assert_eq!((r.start, r.end), (point(-1, 2), point(0, 1)));
    let out = copy::capture(&mut s, "copy", "plain", Config::safe().colors).unwrap();
    assert_eq!(out.text, "中\n文");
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

// Keep the first three quarters of a row precise. Bound the work per
// wakeup even when the mouse is captured far outside the window.
fn drag_step(y: i64, top: u32, rows: usize, height: u32) -> i32 {
    let top = i64::from(top);
    let height = i64::from(height.max(1));
    let bottom = top + rows as i64 * height - 1;
    let (sign, distance) = if y <= top {
        (1, top - y)
    } else if y >= bottom {
        (-1, y - bottom)
    } else {
        return 0;
    };
    sign * (1 + (4 * distance / (3 * height)).min(4) as i32)
}

impl App {
    pub fn scroll(&mut self, n: i32) {
        self.tab().screen.term.scroll_display(Scroll::Delta(n));
        self.dirty = true
    }
    pub fn scroll_tick(&mut self, next: &mut Option<Instant>) {
        if self.selecting.is_none() || self.tabs.is_empty() {
            return;
        }
        let Some(selection) = &self.active().screen.term.selection else {
            self.selecting = None;
            return;
        };
        if matches!(self.selecting, Some(Drag::Linear { .. })) && selection.is_empty() {
            return;
        }
        let y = i64::from(self.pointer.1) - i64::from(self.above_window);
        let step = drag_step(y, self.margins().1, self.size.1, self.cell.1);
        if step == 0 {
            return;
        }
        let grid = self.active().screen.term.grid();
        let available = if step > 0 {
            grid.history_size() - grid.display_offset()
        } else {
            grid.display_offset()
        };
        if available == 0 {
            return;
        }
        if Instant::now() >= self.scroll_time {
            self.scroll(step);
            self.extend();
            self.scroll_time = Instant::now() + Duration::from_millis(45);
            if available <= step.unsigned_abs() as usize || self.selecting.is_none() {
                return;
            }
        }
        *next = Some(next.map_or(self.scroll_time, |due| due.min(self.scroll_time)));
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
                let expected = if block {
                    let end = ((offset + width.div_ceil(2)) / width) as usize;
                    (end != 5).then(|| (end.min(5), end.max(5), true))
                } else if offset == 5 * width {
                    None
                } else if offset < 5 * width {
                    Some((((offset + width / 2) / width) as usize, 6, false))
                } else {
                    let end = ((offset + (width - 1) / 2) / width) as usize;
                    Some((5, end.max(6), false))
                };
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
    // Leave a pixel between crossing the midpoint and entering the hover area.
    app.cell.0 = 12;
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
    assert!(!app.dirty && range(&app.active().screen).is_some());
    app.move_pointer((x, y));
    assert!(app.dirty && range(&app.active().screen).is_none());
    app.move_pointer((x, y));
    assert!(app.dirty, "must preserve pending redraws");

    let right = x + w * app.size.0 as u32;
    app.move_pointer((right - w / 2 + 1, y));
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
    for count in [2, 3] {
        app.pointer = (x, y + 1);
        app.clicks = None;
        for _ in 0..count {
            app.select();
        }
        app.dirty = false;
        app.move_pointer((x + w, y + 1));
        assert!(!app.dirty);
        app.move_pointer((x + 4 * w, y + 1));
        assert_eq!(app.dirty, count == 2);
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
        assert!(app.selecting.is_none() && app.clicks.is_none());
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

#[test]
fn edge_distance_is_symmetric_and_relative_to_cell_height() {
    for h in [12, 22, 32, 48] {
        let bottom = 16 + 40 * h - 1;
        for (d, speed) in [
            (0, 1),
            (1, 1),
            (h / 2, 1),
            (h, 2),
            (2 * h, 3),
            (3 * h, 5),
            (u32::MAX as i64, 5),
        ] {
            assert_eq!(drag_step(16 - d, 16, 40, h as u32), speed);
            assert_eq!(drag_step(bottom + d, 16, 40, h as u32), -speed);
        }
        assert_eq!(drag_step(17, 16, 40, h as u32), 0);
        assert_eq!(drag_step(bottom - 1, 16, 40, h as u32), 0);
    }
    assert_eq!(drag_step(-24, 16, 40, 22), 3);
}

#[cfg(all(test, target_os = "linux"))]
#[test]
fn delayed_drag_wakes_once_and_stops_at_both_limits_or_on_cancel() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::fixture(dir.path().join("config.toml"), "exit 0");
    app.tab().screen.feed(&[b'\n'; 31]); // Eight lines of history.
    let (x, y, _, _) = app.margins();
    let (w, h) = app.cell;
    app.pointer = (x + 5 * w, y + 4 * h);
    app.select();
    app.move_pointer((x, 0));
    app.above_window = 400;
    let tick = |app: &mut App| {
        app.scroll_time = Instant::now() - Duration::from_secs(1);
        let mut next = None;
        app.scroll_tick(&mut next);
        (
            app.active().screen.term.grid().display_offset(),
            next.is_some(),
        )
    };
    assert_eq!(tick(&mut app), (5, true));
    assert_eq!(range(&app.active().screen).unwrap().start.line, Line(-5));
    let earlier = Instant::now();
    let mut next = Some(earlier);
    app.scroll_tick(&mut next);
    assert_eq!(next, Some(earlier));
    assert_eq!(tick(&mut app), (8, false));
    app.dirty = false;
    assert_eq!(tick(&mut app), (8, false));
    assert!(!app.dirty);
    app.move_pointer((x, y + h));
    assert_eq!(tick(&mut app), (8, false));
    app.move_pointer((x, y + 28 * h));
    assert_eq!(tick(&mut app), (3, true));
    assert_eq!(tick(&mut app), (0, false));
    app.move_pointer((x, y));
    app.focus_changed(false);
    assert_eq!(tick(&mut app), (0, false));
}
