use super::*;
use aconsole::config::Tabs;
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Hit {
    Tab(usize),
    TabClose(usize),
    New,
    Close,
    /// The overflow control: its first half scrolls back, its second half
    /// (reported as `Next`) scrolls forward.
    More,
    Next,
    Menu,
}
#[derive(Default, Clone, Copy, Debug, PartialEq)]
pub struct Rect(pub u32, pub u32, pub u32, pub u32);
impl Rect {
    pub fn contains(self, (x, y): (u32, u32)) -> bool {
        x >= self.0 && x < self.0 + self.2 && y >= self.1 && y < self.1 + self.3
    }
}
pub struct Bar {
    /// The first tab shown; scrolled tabs never leave unused room at the end.
    pub first: usize,
    pub area: Rect,
    pub slots: Vec<(Hit, Rect)>,
    pub vertical: bool,
}
/// Sizes of the tab bar: `thick` is the height of a horizontal bar or the
/// width of a vertical one, `row` the height of one entry in a vertical bar.
#[derive(Clone, Copy)]
pub struct Sizes {
    pub cw: u32,
    pub row: u32,
    pub thick: u32,
}
fn layout(t: &Tabs, Rect(x, y, w, h): Rect, s: Sizes, count: usize, offset: usize) -> Bar {
    let Sizes { cw, row, thick } = s;
    let v = matches!(t.position.as_str(), "left" | "right");
    let (x, y) = match t.position.as_str() {
        "bottom" => (x, y + h.saturating_sub(thick)),
        "right" => (x + w.saturating_sub(thick), y),
        _ => (x, y),
    };
    let width = if v { thick.min(w) } else { w };
    let mut b = Bar {
        first: 0,
        area: Rect(x, y, width, if v { h } else { thick }),
        vertical: v,
        slots: vec![],
    };
    let total = if v { h } else { w };
    let button = if v { row } else { 3 * cw };
    // Keep the main menu beyond all configurable buttons, even during overflow.
    let len = total.saturating_sub(button);
    let mut place = |hit, start, size| {
        b.slots.push((
            hit,
            if v {
                Rect(x, y + start, width, size)
            } else {
                Rect(x + start, y, size, thick)
            },
        ))
    };
    let buttons = [(Hit::New, &t.new_button), (Hit::Close, &t.close_button)];
    let count_in = |g: &str| {
        buttons
            .iter()
            .filter(|(_, s)| s.visible && s.position == g)
            .count() as u32
    };
    let mut end = len.saturating_sub(button * count_in("end"));
    let first = button * count_in("start");
    let room = end.saturating_sub(first);
    let room = room.saturating_sub(button * count_in("after_last"));
    let step = if v {
        row
    } else {
        (room / count.max(1) as u32).clamp(12 * cw, 26 * cw)
    };
    let fits = |room: u32| ((room / step.max(1)) as usize).max(1);
    // Show an overflow control when the tabs do not all fit.
    let more = if v { row } else { 5 * cw };
    let overflow = fits(room) < count && room >= more + step;
    let offset = if overflow {
        end -= more;
        offset.min(count.saturating_sub(fits(room - more)))
    } else {
        0
    };
    b.first = offset;
    let mut pos = 0;
    for group in ["start", "after_last", "end"] {
        if group == "after_last" {
            for i in offset..count {
                if pos >= end || end - pos < step.min(if v { row } else { 4 * cw }) {
                    break;
                }
                place(Hit::Tab(i), pos, step.min(end - pos));
                pos += step
            }
        }
        if group == "end" {
            if overflow && len.saturating_sub(button * count_in("end")) >= end + more {
                place(Hit::More, end, more)
            }
            pos = len.saturating_sub(button * count_in("end"))
        }
        for (hit, s) in buttons {
            if s.visible
                && s.position == group
                && pos + button <= if group == "end" { len } else { end }
            {
                place(hit, pos, button);
                pos += button
            }
        }
    }
    place(Hit::Menu, len, total - len);
    b
}
/// The area inside a tab that closes it.
fn close_zone(Rect(x, y, w, h): Rect, cw: u32) -> Option<Rect> {
    let size = (2 * cw + cw / 2).min(h);
    (w >= 8 * cw).then(|| Rect(x + w - size - cw / 2, y, size, h))
}
impl App {
    pub fn px(&self, v: f32) -> u32 {
        (v * self.dpi).round() as u32
    }
    pub fn theme(&self) -> Theme {
        Theme::new(&self.c.colors, &self.c.ui.colors)
    }
    fn sizes(&self) -> Sizes {
        let (cw, ch) = self.cell;
        let vertical = matches!(self.c.tabs.position.as_str(), "left" | "right");
        Sizes {
            cw,
            row: ch + self.px(10.),
            thick: if vertical { 18 * cw } else { ch + self.px(10.) },
        }
    }
    /// Height of the optional menu bar.
    pub fn menu_bar(&self) -> u32 {
        self.c.ui.show_menu_bar as u32 * (self.cell.1 + self.px(8.))
    }
    pub fn margins(&self) -> (u32, u32, u32, u32) {
        let thick = self.sizes().thick;
        let (px, py) = (self.px(10.), self.px(6.));
        let m = self.menu_bar();
        match self.c.tabs.position.as_str() {
            "left" => (thick + px, m + py, thick + 2 * px, m + 2 * py),
            "right" => (px, m + py, thick + 2 * px, m + 2 * py),
            "bottom" => (px, m + py, 2 * px, thick + m + 2 * py),
            _ => (px, thick + m + py, 2 * px, thick + m + 2 * py),
        }
    }
    pub fn bar(&self) -> Bar {
        let top = self.menu_bar();
        layout(
            &self.c.tabs,
            Rect(
                0,
                top,
                self.extent.width,
                self.extent.height.saturating_sub(top),
            ),
            self.sizes(),
            self.tabs.len(),
            self.offset,
        )
    }
    /// The slot under the pointer, without the close area inside a tab.
    pub fn slot(&self) -> Option<(Hit, Rect)> {
        self.bar()
            .slots
            .into_iter()
            .find(|(_, r)| r.contains(self.pointer))
    }
    pub fn hit(&self) -> Option<Hit> {
        self.slot().map(|(h, r)| match h {
            Hit::Tab(i) if close_zone(r, self.cell.0).is_some_and(|z| z.contains(self.pointer)) => {
                Hit::TabClose(i)
            }
            Hit::More => {
                let Rect(x, y, w, h) = r;
                let start = if self.bar().vertical {
                    self.pointer.1 < y + h / 2
                } else {
                    self.pointer.0 < x + w / 2
                };
                if start { Hit::More } else { Hit::Next }
            }
            h => h,
        })
    }
    /// Update the hovered bar item; returns true when the bar must repaint.
    pub fn hover_bar(&mut self) -> bool {
        let h = if self.menu.is_none() && self.dialog.is_none() {
            self.hit()
        } else {
            None
        };
        let changed = h != self.hover_hit;
        self.hover_hit = h;
        self.dirty |= changed;
        changed
    }
    fn close_at(&mut self, i: usize) {
        self.activate(i);
        self.act("close_tab")
    }
    pub fn bar_click(&mut self, b: MouseButton) {
        match (self.hit(), b) {
            (Some(Hit::Tab(i) | Hit::TabClose(i)), MouseButton::Right) => {
                self.activate(i);
                self.popup(8, self.pointer.0, self.pointer.1)
            }
            (Some(Hit::Tab(i) | Hit::TabClose(i)), MouseButton::Middle) => self.close_at(i),
            (Some(Hit::TabClose(i)), MouseButton::Left) => self.close_at(i),
            (Some(Hit::New), MouseButton::Right) => self.popup(6, self.pointer.0, self.pointer.1),
            (Some(Hit::New), MouseButton::Left) => self.act("new_tab"),
            (Some(Hit::Close), MouseButton::Left) => self.act("close_tab"),
            (Some(Hit::Menu), MouseButton::Left) => self.open_panel(),
            (Some(Hit::More), MouseButton::Left) => self.scroll_tabs(-1),
            (Some(Hit::Next), MouseButton::Left) => self.scroll_tabs(1),
            (Some(Hit::Tab(i)), MouseButton::Left) => {
                self.drag = Some(Drag {
                    id: self.tabs[i].id,
                    origin: self.pointer,
                    moved: false,
                    next: Instant::now(),
                })
            }
            _ => (),
        }
    }
    pub fn scroll_tabs(&mut self, dir: isize) {
        self.offset = self
            .bar()
            .first
            .saturating_add_signed(dir)
            .min(self.tabs.len().saturating_sub(1));
        self.offset = self.bar().first;
        self.dirty = true
    }
    pub fn tab_title(&self, i: usize) -> String {
        let prefix = if self.c.tabs.show_numbers {
            self.c
                .tabs
                .number_format
                .replace("{n}", &(i + 1).to_string())
                .replace("{n:02}", &format!("{:02}", i + 1))
        } else {
            String::new()
        };
        format!(
            "{prefix}{}{}",
            if self.tabs[i].pass { "⇢ " } else { "" },
            self.tabs[i].label()
        )
    }
    pub fn draw_tabs(&self, c: &mut Canvas) {
        let bar = self.bar();
        let th = self.theme();
        let (cw, ch) = (c.cw, c.ch);
        let Rect(x, y, w, h) = bar.area;
        c.rect(x, y, w, h, th.bar);
        // A hairline separates the bar from the terminal.
        let line = self.px(1.).max(1);
        match self.c.tabs.position.as_str() {
            "left" => c.rect(x + w - line, y, line, h, th.border),
            "right" => c.rect(x, y, line, h, th.border),
            "bottom" => c.rect(x, y, w, line, th.border),
            _ => c.rect(x, y + h - line, w, line, th.border),
        }
        let hover = self.hover_hit;
        let dragging = self.drag.as_ref().is_some_and(|d| d.moved);
        let icon = (ch * 9 / 20).max(5);
        for (hit, r) in bar.slots.iter().copied() {
            let Rect(x, y, w, h) = r;
            let hovered = hover.is_some_and(|hv| match (hv, hit) {
                (Hit::TabClose(a) | Hit::Tab(a), Hit::Tab(b)) => a == b,
                (Hit::Next, Hit::More) => true,
                (a, b) => a == b,
            });
            let (cx, cy) = (x + w / 2, y + h / 2);
            let inset = self.px(4.);
            let pill = |c: &mut Canvas, color| {
                c.round(
                    x + inset / 2,
                    y + inset,
                    w.saturating_sub(inset),
                    h.saturating_sub(2 * inset),
                    self.px(5.),
                    color,
                )
            };
            match hit {
                Hit::New => {
                    if hovered {
                        pill(c, th.hover)
                    }
                    c.plus(cx, cy, icon, if hovered { th.fg } else { th.muted })
                }
                Hit::Close => {
                    if hovered {
                        pill(c, th.hover)
                    }
                    c.cross(cx, cy, icon * 4 / 5, if hovered { th.fg } else { th.muted })
                }
                Hit::Menu => {
                    let open = self.menu.as_ref().is_some_and(|m| m.panel());
                    if open || hovered {
                        pill(c, if open { th.selection } else { th.hover })
                    }
                    c.hamburger(
                        cx,
                        cy,
                        cw * 4 / 3,
                        if open || hovered { th.fg } else { th.muted },
                    )
                }
                Hit::More => {
                    // "‹ 9 ›": how many tabs are out of view, with an arrow
                    // lit for each direction that has hidden tabs.
                    let shown = bar
                        .slots
                        .iter()
                        .filter(|(h, _)| matches!(h, Hit::Tab(_)))
                        .count();
                    let before = bar.first;
                    let after = self.tabs.len().saturating_sub(bar.first + shown);
                    if hovered {
                        pill(c, th.hover)
                    }
                    let n = (before + after).to_string();
                    let lit = |on: bool| if on { th.fg } else { th.faint };
                    let (back, next) = if bar.vertical {
                        ("↑", "↓")
                    } else {
                        ("‹", "›")
                    };
                    let tw = (cells(&n) + 4) * cw;
                    let left = x + w.saturating_sub(tw) / 2;
                    c.grid(left, y, h, back, lit(before > 0));
                    c.grid(left + 2 * cw, y, h, &n, th.muted);
                    c.grid(left + (cells(&n) + 3) * cw, y, h, next, lit(after > 0));
                }
                Hit::TabClose(_) | Hit::Next => (),
                Hit::Tab(i) => {
                    let active = i == self.index;
                    if active {
                        c.rect(x, y, w, h, th.bg);
                        let a = self.px(2.).max(2);
                        match self.c.tabs.position.as_str() {
                            "left" => c.rect(x, y, a, h, th.accent),
                            "right" => c.rect(x + w - a, y, a, h, th.accent),
                            "bottom" => c.rect(x, y + h - a, w, a, th.accent),
                            _ => c.rect(x, y, w, a, th.accent),
                        }
                    } else if hovered {
                        c.rect(x, y, w, h, th.hover)
                    } else if !bar.vertical {
                        // A short divider between inactive tabs.
                        c.rect(x + w - line, y + h / 4, line, h / 2, th.border)
                    }
                    if dragging && r.contains(self.pointer) {
                        if bar.vertical {
                            c.rect(x, y, w, 3, th.accent)
                        } else {
                            c.rect(x, y, 3, h, th.accent)
                        }
                    }
                    let stripe = self.px(3.).max(2);
                    if self.tabs[i].color != 0 {
                        let s = if active { 0 } else { h / 5 };
                        c.round(
                            x + self.px(3.),
                            y + s + self.px(3.),
                            stripe,
                            h.saturating_sub(2 * s + 2 * self.px(3.)),
                            stripe / 2,
                            dialog::COLORS[self.tabs[i].color],
                        )
                    }
                    let close = close_zone(r, cw).filter(|_| active || hovered);
                    let left = x + cw;
                    let right = close.map_or(x + w - cw / 2, |z| z.0);
                    let mut room = right.saturating_sub(left) / cw;
                    let mut tx = left;
                    // Activity marks become colored dots when the tab is not closable.
                    let mark = match self.tabs[i].activity {
                        "× " => Some(th.danger),
                        "! " => Some(th.warn),
                        "" => None,
                        _ => Some(th.accent),
                    };
                    if let Some(m) = mark
                        && close.is_none()
                    {
                        let r = (ch / 8).max(2);
                        c.dot(tx + r + 1, y + h / 2, r, m);
                        tx += cw + cw / 2;
                        room = room.saturating_sub(2)
                    }
                    let label = ellipsize(&self.tab_title(i), room);
                    let color = if active || hovered { th.fg } else { th.muted };
                    c.label(tx, y, h, &label, color);
                    if let Some(z) = close {
                        let Rect(zx, zy, zw, zh) = z;
                        let over = hover == Some(Hit::TabClose(i));
                        if over {
                            let s = zw.min(zh).saturating_sub(self.px(6.));
                            c.round(
                                zx + (zw - s) / 2,
                                zy + (zh - s) / 2,
                                s,
                                s,
                                self.px(4.),
                                th.hover,
                            )
                        }
                        c.cross(
                            zx + zw / 2,
                            zy + zh / 2,
                            icon * 2 / 3,
                            if over { th.fg } else { th.muted },
                        )
                    }
                }
            }
        }
    }
}
#[cfg(test)]
const SIZES: Sizes = Sizes {
    cw: 10,
    row: 20,
    thick: 160,
};
#[test]
fn buttons() {
    let mut t = Config::safe().tabs;
    for side in ["left", "right", "top", "bottom"] {
        t.position = side.into();
        for a in ["start", "end", "after_last", ""] {
            for b in ["start", "end", "after_last", ""] {
                t.new_button.visible = !a.is_empty();
                t.new_button.position = a.into();
                t.close_button.visible = !b.is_empty();
                t.close_button.position = b.into();
                let bar = layout(&t, Rect(0, 0, 800, 500), SIZES, 2, 0);
                assert_eq!(
                    bar.slots.len(),
                    3 + usize::from(!a.is_empty()) + usize::from(!b.is_empty())
                );
                assert_eq!(bar.vertical, matches!(side, "left" | "right"));
            }
        }
    }
}
#[test]
fn menu_stays_at_the_end_without_overlapping_tabs_or_buttons() {
    let mut t = Config::safe().tabs;
    t.new_button.position = "end".into();
    for side in ["top", "bottom", "left", "right"] {
        t.position = side.into();
        for (w, h) in [(803, 503), (20, 12)] {
            let bar = layout(&t, Rect(0, 20, w, h), SIZES, 100, 7);
            let (hit, rect) = bar.slots.last().unwrap();
            assert_eq!(*hit, Hit::Menu);
            let Rect(x, y, width, height) = *rect;
            if bar.vertical {
                assert_eq!(y + height, 20 + h);
                assert_eq!(height, h.min(20));
            } else {
                assert_eq!(x + width, w);
                assert_eq!(width, w.min(30));
            }
            assert_eq!(
                bar.slots.iter().filter(|(_, r)| r.contains((x, y))).count(),
                1
            );
        }
    }
}
pub struct Drag {
    pub id: u64,
    pub origin: (u32, u32),
    pub moved: bool,
    pub next: Instant,
}
fn reorder<T>(list: &mut Vec<T>, from: usize, to: usize) {
    let item = list.remove(from);
    list.insert(to, item)
}
impl App {
    pub fn drop_tab(&mut self) {
        let Some(d) = self.drag.take() else { return };
        self.dirty = true;
        if let Some((Hit::Tab(to), _)) = self.slot()
            && let Some(from) = self.tabs.iter().position(|t| t.id == d.id)
        {
            if !d.moved {
                self.activate(from);
                return;
            }
            let active = self.active().id;
            reorder(&mut self.tabs, from, to);
            self.index = self.tabs.iter().position(|t| t.id == active).unwrap();
        }
    }
    pub fn drag_tick(&mut self, next: &mut Option<Instant>) {
        let Some(d) = &self.drag else { return };
        if !d.moved || self.tabs.is_empty() {
            return;
        }
        let b = self.bar();
        if !b.area.contains(self.pointer) {
            return;
        }
        let Rect(x, y, w, h) = b.area;
        let (p, len) = if b.vertical {
            (self.pointer.1 - y, h)
        } else {
            (self.pointer.0 - x, w)
        };
        let dir = if p < 24 {
            -1
        } else if p + 36 > len {
            1
        } else {
            return;
        };
        let d = self.drag.as_mut().unwrap();
        if d.next <= Instant::now() {
            self.offset = self
                .offset
                .saturating_add_signed(dir)
                .min(self.tabs.len() - 1);
            d.next = Instant::now() + Duration::from_millis(120);
            self.dirty = true;
        }
        *next = Some(d.next)
    }
}
#[test]
fn tabs_shrink_then_overflow() {
    let mut t = Config::safe().tabs;
    t.position = "top".into();
    let tabs = |n, offset| {
        let bar = layout(&t, Rect(0, 0, 1000, 500), SIZES, n, offset);
        let widths: Vec<_> = bar
            .slots
            .iter()
            .filter_map(|(h, r)| matches!(h, Hit::Tab(_)).then_some(r.2))
            .collect();
        let more = bar.slots.iter().any(|(h, _)| *h == Hit::More);
        (widths, more)
    };
    let (w, more) = tabs(2, 0);
    assert_eq!((w, more), (vec![260, 260], false));
    let (w, more) = tabs(6, 0);
    assert!(w.iter().all(|&w| (120..260).contains(&w)) && w.len() == 6 && !more);
    let (w, more) = tabs(40, 0);
    assert!(more && w.len() < 40 && w[..w.len() - 1].iter().all(|&w| w == 120));
    // Scrolling to the end still fills the bar with the last tabs.
    let (end, _) = tabs(40, 39);
    assert!(end.len() + 1 >= w.len());
    let bar = layout(&t, Rect(0, 0, 1000, 500), SIZES, 40, 39);
    assert_eq!(bar.first + end.len(), 40);
    assert!(!tabs(3, 1).1);
}
#[test]
fn close_zone_only_on_wide_tabs() {
    assert!(close_zone(Rect(0, 0, 60, 20), 10).is_none());
    let z = close_zone(Rect(100, 0, 200, 30), 10).unwrap();
    assert!(z.0 + z.2 <= 300 && z.0 > 200);
}
#[test]
fn order() {
    let mut v: Vec<_> = (1..=20).collect();
    reorder(&mut v, 19, 0);
    assert_eq!(&v[..3], &[20, 1, 2]);
}
