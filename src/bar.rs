use super::*;
use aconsole::config::Tabs;
use frame::Control;
pub const SYNC_ORANGE: [u8; 3] = [248, 137, 39];
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Hit {
    Tab(usize),
    TabClose(usize),
    New,
    Close,
    /// The overflow control "‹ 9 ›": its first third scrolls back, the number
    /// (reported as `List`) lists every tab and the rest (`Next`) scrolls forward.
    More,
    List,
    Next,
    Menu,
    Window(Control),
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
    pub controls: bool,
}
fn layout(t: &Tabs, Rect(x, y, w, h): Rect, s: Sizes, count: usize, offset: usize) -> Bar {
    let Sizes {
        cw,
        row,
        thick,
        controls,
    } = s;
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
    // Vertical bars share a single row between the three window controls.
    // Keep a draggable gap even when tabs overflow. The menu takes priority
    // when the window is too small to fit controls.
    let group = if v { row } else { 3 * button };
    let controls = controls && total >= group + 2 * button && width >= 3;
    let menu_end = if controls { total - group } else { total };
    let menu_start = menu_end.saturating_sub(button);
    let len = if controls {
        menu_start.saturating_sub(button)
    } else {
        menu_start
    };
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
    let mut room = room.saturating_sub(button * count_in("after_last"));
    let min_slot = if v {
        row
    } else {
        Tabs::WIDTH_CELLS.start() * cw
    };
    let step = if v {
        row
    } else {
        (room / count.max(1) as u32).clamp(t.min_width * cw, Tabs::WIDTH_CELLS.end() * cw)
    };
    let fits = |room: u32| ((room / step.max(1)) as usize).max(1);
    // In a narrow window, allow one clipped tab alongside the scroll control.
    let more = if v { row } else { 5 * cw };
    let overflow = fits(room) < count && room >= more + min_slot;
    if overflow {
        end -= more;
        room -= more;
    }
    let last_offset = count.saturating_sub(fits(room));
    let offset = offset.min(last_offset);
    let step = step.min(room.max(min_slot));
    b.first = offset;
    let mut pos = 0;
    for group in ["start", "after_last", "end"] {
        if group == "after_last" {
            // Until the last page, other whole tabs can use the space set
            // aside for buttons that scroll with the final tab.
            let at_end = offset == last_offset;
            let limit = if at_end { count } else { count - 1 };
            for i in offset..limit {
                if end.saturating_sub(pos) < step {
                    break;
                }
                place(Hit::Tab(i), pos, step);
                pos += step
            }
            if !at_end {
                continue;
            }
        }
        if group == "end" {
            if overflow {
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
    place(Hit::Menu, menu_start, menu_end - menu_start);
    if controls {
        for (i, control) in [Control::Minimize, Control::Maximize, Control::Close]
            .into_iter()
            .enumerate()
        {
            let i = i as u32;
            let r = if v {
                let left = width * i / 3;
                Rect(x + left, y + menu_end, width * (i + 1) / 3 - left, row)
            } else {
                Rect(x + menu_end + i * button, y, button, thick)
            };
            b.slots.push((Hit::Window(control), r));
        }
    }
    b
}
/// Mark background activity by shape as well as color: a dot for new output, an
/// exclamation mark for a bell and a square for a finished session.
pub fn draw_activity(c: &mut Canvas, x: u32, cy: u32, activity: Activity, th: &Theme) {
    let r = (c.ch / 6).max(3);
    let cx = x + r + 1;
    match activity {
        Activity::None => (),
        Activity::Output => c.dot(cx, cy, r, th.accent),
        Activity::Bell => {
            let t = (r / 2).max(2);
            let left = cx - t / 2;
            let top = cy.saturating_sub(r + t);
            c.rect(left, top, t, 2 * r, th.warn);
            c.rect(left, top + 2 * r + t.div_ceil(2), t, t, th.warn)
        }
        Activity::Ended => c.rect(cx - r, cy.saturating_sub(r), 2 * r, 2 * r, th.danger),
    }
}
/// The parts of a tab after its left edge, with the title's width in cells.
struct TitleArea {
    mark: u32,
    x: u32,
    room: u32,
}
#[derive(Clone, Copy, PartialEq)]
enum TipTarget {
    Tab(u64),
    Menu,
}
/// Shown once the pointer has rested on the tab or menu button.
pub struct Tip {
    target: TipTarget,
    due: Instant,
    shown: bool,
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
        Theme::new(&self.c.ui)
    }
    fn tab_thickness(&self) -> u32 {
        if matches!(self.c.tabs.position.as_str(), "left" | "right") {
            let cw = self.cell.0;
            let width = self.c.tabs.vertical_width * cw;
            // Leave at least half of the window to the terminal. Before the window
            // exists, its size is still derived from this width.
            match self.extent.width {
                0 => width,
                w => width.min((w / 2).max(18 * cw)),
            }
        } else {
            self.cell.1 + self.px(10.)
        }
    }
    fn sizes(&self) -> Sizes {
        let (cw, ch) = self.cell;
        Sizes {
            cw,
            row: ch + self.px(10.),
            thick: self.tab_thickness(),
            controls: self.frameless(),
        }
    }
    /// Height of the optional menu bar.
    pub fn menu_bar(&self) -> u32 {
        self.c.ui.show_menu_bar as u32 * (self.cell.1 + self.px(8.))
    }
    pub fn margins(&self) -> (u32, u32, u32, u32) {
        let thick = self.tab_thickness();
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
    pub fn reveal_tab(&mut self) {
        if !self
            .bar()
            .slots
            .iter()
            .any(|(hit, _)| *hit == Hit::Tab(self.index))
        {
            self.offset = self.index;
        }
    }
    /// The slot under the pointer, without the close area inside a tab.
    pub fn slot(&self) -> Option<(Hit, Rect)> {
        self.bar()
            .slots
            .into_iter()
            .find(|(_, r)| r.contains(self.pointer))
    }
    fn tab_close_zone(&self, r: Rect, active_or_hovered: bool) -> Option<Rect> {
        match self.c.tabs.tab_close_button.as_str() {
            "never" => None,
            "active_or_hover" if !active_or_hovered => None,
            _ => close_zone(r, self.cell.0),
        }
    }
    pub fn hit(&self) -> Option<Hit> {
        self.slot().map(|(h, r)| match h {
            // The pointer is already over this tab, even on the first motion.
            Hit::Tab(i)
                if self
                    .tab_close_zone(r, true)
                    .is_some_and(|z| z.contains(self.pointer)) =>
            {
                Hit::TabClose(i)
            }
            Hit::More => match (self.pointer.0 - r.0) * 3 / r.2.max(1) {
                0 => Hit::More,
                1 => Hit::List,
                _ => Hit::Next,
            },
            h => h,
        })
    }
    /// Update the hovered bar item; returns true when the bar must repaint.
    pub fn hover_bar(&mut self) -> bool {
        let h = if self.menu.is_none() && self.list.is_none() && self.dialog.is_none() {
            self.hit()
        } else {
            None
        };
        let changed = h != self.hover_hit;
        self.hover_hit = h;
        self.dirty |= changed;
        if changed {
            self.expect_tip()
        }
        changed
    }
    fn close_at(&mut self, i: usize) {
        self.activate(i);
        self.act("close_tab")
    }
    pub fn bar_click(&mut self, b: MouseButton) {
        let hit = self.hit();
        if b == MouseButton::Left && self.frameless() && self.frame_press(hit) {
            return;
        }
        match (hit, b) {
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
            (Some(Hit::List), MouseButton::Left) => self.act("tab_list"),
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
    /// Left edge of a tab's color mark.
    fn color_mark(&self, x: u32) -> u32 {
        let right = self.c.tabs.position == "right";
        x + self.px(3.).max(2) + if right { self.px(2.) } else { 0 }
    }
    /// Where a tab's title goes, after its color and activity marks.
    fn title_area(&self, i: usize, Rect(x, _, w, _): Rect, close: Option<Rect>) -> TitleArea {
        let cw = self.cell.0;
        let mut mark = x + cw;
        if self.tabs[i].color != 0 {
            mark = mark.max(self.color_mark(x) + self.px(3.).max(2) + self.px(2.))
        }
        let right = close.map_or(x + w - cw / 2, |z| z.0);
        let room = right.saturating_sub(mark) / cw;
        if self.tabs[i].activity == Activity::None {
            TitleArea {
                mark,
                x: mark,
                room,
            }
        } else {
            TitleArea {
                mark,
                x: mark + cw + cw / 2,
                room: room.saturating_sub(2),
            }
        }
    }
    /// The tab under the pointer, unless something else covers the bar.
    fn tip_target(&self) -> Option<(Hit, TipTarget)> {
        if self.menu.is_some() || self.list.is_some() || self.dialog.is_some() {
            return None;
        }
        match self.hover_hit {
            Some(Hit::Tab(i) | Hit::TabClose(i)) if self.drag.is_none() => self
                .tabs
                .get(i)
                .map(|tab| (Hit::Tab(i), TipTarget::Tab(tab.id))),
            Some(Hit::Menu) if self.sync_input != SyncInput::Off && self.drag.is_none() => {
                Some((Hit::Menu, TipTarget::Menu))
            }
            _ => None,
        }
    }
    /// What the bar cannot show about a tab: a title that was cut, and what its mark means.
    fn tip_lines(&self, i: usize) -> Vec<String> {
        let l = self.lang;
        let Some((_, r)) = (self.bar().slots.into_iter()).find(|(h, _)| *h == Hit::Tab(i)) else {
            return vec![];
        };
        let title = self.tab_title(i);
        let status = match (self.tabs[i].activity, &self.tabs[i].finished) {
            (Activity::None, _) => None,
            (Activity::Output, _) => Some(l.tr("New output", "有新輸出").into()),
            (Activity::Bell, _) => Some(l.tr("Bell", "響鈴").into()),
            (Activity::Ended, Some(Ok(code))) if l.0 => Some(format!("已結束（結束碼 {code}）")),
            (Activity::Ended, Some(Ok(code))) => Some(format!("Ended (exit code {code})")),
            (Activity::Ended, _) => Some(l.tr("Ended with an error", "因錯誤結束").into()),
        };
        let cut = cells(&title) > self.title_area(i, r, self.tab_close_zone(r, true)).room;
        let member = self.sync_input.member(&self.tabs[i]);
        if !cut && status.is_none() && !member {
            return vec![];
        }
        let room = (self.extent.width / self.cell.0).saturating_sub(4);
        let mut lines = banner_lines(&title, room.clamp(1, 72), 4);
        if member {
            lines.push(self.sync_status());
        }
        lines.extend(status);
        lines
    }
    /// Start or stop waiting for a tooltip after the hovered tab changed.
    fn expect_tip(&mut self) {
        let hovered = self.tip_target().filter(|&(hit, _)| match hit {
            Hit::Tab(i) => !self.tip_lines(i).is_empty(),
            _ => true,
        });
        let old = self.tip.take();
        self.tip = hovered.map(|(_, target)| {
            match old {
                Some(tip) if tip.target == target => tip,
                // Once one tooltip is open, its neighbors follow without a delay.
                old => Tip {
                    target,
                    due: Instant::now() + Duration::from_millis(500),
                    shown: old.is_some_and(|t| t.shown),
                },
            }
        });
    }
    /// Show the tooltip once its delay has passed. Waits for one deadline only.
    pub fn tip_tick(&mut self, next: &mut Option<Instant>) {
        let hovered = self.tip_target().map(|(_, t)| t);
        let Some(tip) = &mut self.tip else { return };
        if hovered != Some(tip.target) {
            self.dirty |= tip.shown;
            self.tip = None;
        } else if !tip.shown {
            if tip.due <= Instant::now() {
                tip.shown = true;
                self.dirty = true;
            } else {
                *next = Some(next.map_or(tip.due, |n| n.min(tip.due)))
            }
        }
    }
    /// The tooltip next to its tab, on the terminal side of the bar.
    pub fn draw_tab_tip(&self, c: &mut Canvas) -> Rect {
        let shown = self.tip.as_ref().filter(|t| t.shown).map(|t| t.target);
        let Some((hit, _)) = self.tip_target().filter(|&(_, t)| Some(t) == shown) else {
            return Rect::default();
        };
        let bar = self.bar();
        let (lines, status) = match hit {
            Hit::Tab(i) => (self.tip_lines(i), self.tabs[i].activity != Activity::None),
            _ => (vec![self.sync_status()], false),
        };
        let slot = bar.slots.iter().find(|(h, _)| *h == hit);
        let (Some(&(_, r)), false) = (slot, lines.is_empty()) else {
            return Rect::default();
        };
        let th = self.theme();
        let (pad, gap) = (self.px(6.), self.px(4.));
        let widest = lines.iter().map(|l| cells(l)).max().unwrap_or(0);
        let w = (widest * c.cw + 2 * pad).min(c.width);
        let h = lines.len() as u32 * c.ch + 2 * pad;
        let area = bar.area;
        let (x, y) = match self.c.tabs.position.as_str() {
            "bottom" => (r.0, area.1.saturating_sub(h + gap)),
            "left" => (area.0 + area.2 + gap, r.1),
            "right" => (area.0.saturating_sub(w + gap), r.1),
            _ => (r.0, area.1 + area.3 + gap),
        };
        let x = x.min(c.width.saturating_sub(w));
        let y = y.min(c.height.saturating_sub(h));
        c.panel([x, y, w, h], self.px(5.), th.raised, th.border, th.dark);
        for (n, line) in lines.iter().enumerate() {
            let last = status && n + 1 == lines.len();
            let color = if last { th.muted } else { th.fg };
            c.grid(x + pad, y + pad + n as u32 * c.ch, c.ch, line, color)
        }
        Rect(x, y, w, h)
    }
    pub fn draw_tabs(&self, c: &mut Canvas) {
        let bar = self.bar();
        let th = self.theme();
        let (cw, ch) = (c.cw, c.ch);
        let Rect(x, y, w, h) = bar.area;
        c.rect(x, y, w, h, th.bar);
        let line = self.px(1.).max(1);
        let stripe = self.px(3.).max(2);
        let mut active_slot = None;
        let hover = self.hover_hit;
        let dragging = self.drag.as_ref().is_some_and(|d| d.moved);
        let icon = (ch * 9 / 20).max(5);
        for (hit, r) in bar.slots.iter().copied() {
            let Rect(x, y, w, h) = r;
            let hovered = hover.is_some_and(|hv| match (hv, hit) {
                (Hit::TabClose(a) | Hit::Tab(a), Hit::Tab(b)) => a == b,
                (Hit::Next | Hit::List, Hit::More) => true,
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
                Hit::Window(control) => {
                    let close = control == Control::Close;
                    let bg = if hovered && close {
                        th.danger
                    } else if hovered {
                        th.hover
                    } else {
                        th.bar
                    };
                    let fg = if hovered && close {
                        if luma(bg) > 0.5 { [0; 3] } else { [255; 3] }
                    } else {
                        th.fg
                    };
                    if hovered {
                        c.rect(x, y, w, h, bg);
                    }
                    let size = icon.min(w).min(h);
                    let left = cx - size / 2;
                    let top = cy - size / 2;
                    match control {
                        Control::Minimize => c.rect(left, cy, size, line, fg),
                        Control::Maximize => {
                            let d = if self.frame.maximized { size / 4 } else { 0 };
                            let side = size - d;
                            if d > 0 {
                                c.boxed([left + d, top, side, side], 0, bg, fg);
                            }
                            c.boxed([left, top + d, side, side], 0, bg, fg);
                        }
                        Control::Close => c.cross(cx, cy, size, fg),
                    }
                }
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
                        if self.sync_input != SyncInput::Off {
                            SYNC_ORANGE
                        } else if open || hovered {
                            th.fg
                        } else {
                            th.muted
                        },
                    )
                }
                Hit::More => {
                    // "‹ 9 ›": how many tabs are out of view, with an arrow
                    // lit for each direction that has hidden tabs. The number
                    // opens the list of all tabs.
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
                    let number = if hover == Some(Hit::List) {
                        th.fg
                    } else {
                        th.muted
                    };
                    c.grid(left + 2 * cw, y, h, &n, number);
                    c.grid(left + (cells(&n) + 3) * cw, y, h, next, lit(after > 0));
                }
                Hit::TabClose(_) | Hit::Next | Hit::List => (),
                Hit::Tab(i) => {
                    let active = i == self.index;
                    if active {
                        active_slot = Some(r);
                        c.rect(x, y, w, h, th.active_tab_fill());
                    } else if hovered {
                        pill(c, th.hover)
                    } else if !bar.vertical {
                        // A short divider between inactive tabs.
                        c.rect(x + w - line, y + h / 4, line, h / 2, th.border)
                    }
                    // The outside edge leaves the active seam and all hit boxes intact.
                    if self.sync_input.member(&self.tabs[i]) {
                        let d = stripe.min(w).min(h);
                        let gap = line.min(w / 2).min(h / 2);
                        match self.c.tabs.position.as_str() {
                            "left" => c.rect(x, y + gap, d, h - 2 * gap, SYNC_ORANGE),
                            "right" => c.rect(x + w - d, y + gap, d, h - 2 * gap, SYNC_ORANGE),
                            "bottom" => c.rect(x + gap, y + h - d, w - 2 * gap, d, SYNC_ORANGE),
                            _ => c.rect(x + gap, y, w - 2 * gap, d, SYNC_ORANGE),
                        }
                    }
                    if dragging && r.contains(self.pointer) {
                        if bar.vertical {
                            c.rect(x, y, w, 3, th.accent)
                        } else {
                            c.rect(x, y, 3, h, th.accent)
                        }
                    }
                    let close = self.tab_close_zone(r, active || hovered);
                    let text = self.title_area(i, r, close);
                    if self.tabs[i].color != 0 {
                        // Leave a gap between the tab color and the active edge.
                        let gap = self.px(2.);
                        let inset_y = stripe + if active { gap } else { h / 5 };
                        c.round(
                            self.color_mark(x),
                            y + inset_y,
                            stripe,
                            h.saturating_sub(2 * inset_y),
                            stripe / 2,
                            dialog::COLORS[self.tabs[i].color],
                        );
                    }
                    // Keep background activity visible even with a permanent close button.
                    draw_activity(c, text.mark, y + h / 2, self.tabs[i].activity, &th);
                    let label = ellipsize(&self.tab_title(i), text.room);
                    let color = if active || hovered { th.fg } else { th.muted };
                    c.label(text.x, y, h, &label, color);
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
                                mix(th.hover, th.fg, 0.12),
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
        // Paint the seam last so no slot can interrupt it. The active marker
        // replaces its segment of the hairline on the terminal-facing side.
        let mut edge = |Rect(x, y, w, h), thickness: u32, color| {
            let d = thickness.min(if bar.vertical { w } else { h });
            match self.c.tabs.position.as_str() {
                "left" => c.rect(x + w - d, y, d, h, color),
                "right" => c.rect(x, y, d, h, color),
                "bottom" => c.rect(x, y, w, d, color),
                _ => c.rect(x, y + h - d, w, d, color),
            }
        };
        edge(bar.area, line, th.border);
        if let Some(r) = active_slot {
            edge(r, stripe, th.accent);
        }
    }
}
#[cfg(test)]
const SIZES: Sizes = Sizes {
    cw: 10,
    row: 20,
    thick: 160,
    controls: false,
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
fn horizontal_min_width_controls_overflow_and_keeps_whole_tabs() {
    let mut t = Config::safe().tabs;
    let area = Rect(0, 0, 1000, 500);
    for side in ["top", "bottom"] {
        t.position = side.into();
        t.min_width = 4;
        let compact = layout(&t, area, SIZES, 20, 9);
        assert_eq!(compact.first, 0);
        assert_eq!(compact.slots[19].0, Hit::Tab(19));
        assert_eq!(compact.slots[19].1.2, 47);
        assert!(!compact.slots.iter().any(|(h, _)| *h == Hit::More));

        t.min_width = 20;
        for (offset, first) in [(0, 0), (4, 1)] {
            let bar = layout(&t, area, SIZES, 5, offset);
            assert_eq!(bar.first, first);
            for (i, &(hit, r)) in bar.slots[..4].iter().enumerate() {
                assert_eq!((hit, r.2), (Hit::Tab(first + i), 200));
            }
            assert_eq!(
                bar.slots[4].0,
                if first == 0 { Hit::More } else { Hit::New }
            );
            assert!(bar.slots.iter().any(|(h, _)| *h == Hit::More));
        }
    }
    for side in ["left", "right"] {
        t.position = side.into();
        t.min_width = 4;
        let narrow = layout(&t, area, SIZES, 40, 3);
        t.min_width = 26;
        assert_eq!(narrow.slots, layout(&t, area, SIZES, 40, 3).slots);
    }
}
#[test]
fn narrow_window_can_scroll_even_when_one_tab_needs_clipping() {
    let mut t = Config::safe().tabs;
    t.min_width = 26;
    let bar = layout(&t, Rect(0, 0, 260, 500), SIZES, 3, 2);
    assert_eq!(bar.first, 2);
    assert_eq!(bar.slots[0].0, Hit::Tab(2));
    assert_eq!(bar.slots[0].1.2, 150);
    assert_eq!(bar.slots[1].0, Hit::New);
    assert_eq!(bar.slots[2].0, Hit::More);
    assert_eq!(bar.slots[3].0, Hit::Menu);
}
#[test]
fn close_zone_only_on_wide_tabs() {
    assert!(close_zone(Rect(0, 0, 60, 20), 10).is_none());
    let z = close_zone(Rect(100, 0, 200, 30), 10).unwrap();
    assert!(z.0 + z.2 <= 300 && z.0 > 200);
}
#[cfg(all(test, target_os = "linux"))]
#[test]
fn wide_tabs_keep_the_active_session_visible_after_resize_and_close() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::fixture(dir.path().join("config.toml"), "exec cat");
    app.c.tabs.min_width = 26;
    for _ in 0..2 {
        app.tabs.push(Tab::spawn(
            &app.c,
            app.size,
            app.wake.clone(),
            String::new(),
            app.active().command.clone(),
        ));
    }
    app.extent = PhysicalSize::new(90 * app.cell.0, 420);
    app.activate(2);
    assert_eq!(app.bar().first, 0);
    app.pending = Some(PhysicalSize::new(40 * app.cell.0, 420));
    app.resize();
    assert_eq!(app.bar().first, 2);
    app.remove(&[app.active().id]);
    assert_eq!(app.index, 1);
    assert_eq!(app.bar().first, 1);
}
#[cfg(all(test, target_os = "linux"))]
#[test]
fn tab_close_modes_control_paint_and_clicks_without_hiding_activity() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::fixture(dir.path().join("test.toml"), "exec cat");
    app.tabs.push(Tab::spawn(
        &app.c,
        app.size,
        app.wake.clone(),
        String::new(),
        app.active().command.clone(),
    ));
    app.extent = PhysicalSize::new(880, 420);
    let mut frame = vec![0; 880 * 420 * 4];
    app.tabs[1].activity = Activity::Bell;
    let th = app.theme();
    let (cw, ch) = app.cell;
    for side in ["top", "bottom", "left", "right"] {
        app.c.tabs.position = side.into();
        let bar = app.bar();
        let center = |i: usize| {
            let Rect(x, y, w, h) = close_zone(bar.slots[i].1, cw).unwrap();
            (x + w / 2, y + h / 2)
        };
        let Rect(x, y, _, h) = bar.slots[1].1;
        for (mode, active, background) in [
            ("always", true, true),
            ("active_or_hover", true, false),
            ("never", false, false),
        ] {
            app.c.tabs.tab_close_button = mode.into();
            for hover in [false, true] {
                app.pointer = if hover { center(1) } else { (440, 210) };
                app.hover_bar();
                app.paint(&mut frame, false);
                let pixel = |(x, y)| {
                    let p = ((y * app.extent.width + x) * 4) as usize;
                    &frame[p..p + 3]
                };
                assert_eq!(pixel(center(0)) == th.muted, active);
                assert_eq!(pixel((x + cw + (ch / 6).max(3) + 1, y + h / 2)), th.warn);
                if hover {
                    assert_eq!(pixel(center(1)) == th.fg, active);
                    assert_eq!(
                        app.hit(),
                        Some(if active {
                            Hit::TabClose(1)
                        } else {
                            Hit::Tab(1)
                        })
                    );
                } else {
                    assert_eq!(pixel(center(1)) == th.muted, background);
                }
            }
        }
    }

    // The hidden button's old bounds now act like the rest of the tab.
    app.click(MouseButton::Left, true);
    app.click(MouseButton::Left, false);
    assert!(app.dialog.is_none());
    assert_eq!(app.index, 1);
    app.click(MouseButton::Middle, true);
    assert!(matches!(&app.dialog.as_ref().unwrap().job,
        dialog::Job::Close(ids) if ids == &[app.tabs[1].id]));
}
#[cfg(all(test, target_os = "linux"))]
#[test]
fn active_tab_and_hover_share_a_continuous_terminal_edge() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::fixture(dir.path().join("test.toml"), "exec cat");
    app.tabs.push(Tab::spawn(
        &app.c,
        app.size,
        app.wake.clone(),
        String::new(),
        portable_pty::CommandBuilder::new("/bin/cat"),
    ));
    app.extent = PhysicalSize::new(880, 420);
    let mut frame = vec![0; 880 * 420 * 4];
    app.tabs[0].color = 1;
    // Keep the terminal black on every interface scheme.
    app.c.colors = aconsole::scheme::get("high-contrast-dark").unwrap().colors;
    for side in ["top", "bottom", "left", "right"] {
        app.c.tabs.position = side.into();
        for scale in [1, 2] {
            app.dpi = scale as f32;
            app.cell = app.fonts.metrics(&app.c.font, app.dpi);
            app.fonts.clear();
            let bar = app.bar();
            let Rect(x, y, w, h) = bar.slots[0].1;
            let Rect(hx, hy, hw, hh) = bar.slots[1].1;
            app.pointer = (hx + hw / 2, hy + hh / 2);
            app.hover_bar();
            for scheme in aconsole::scheme::SCHEMES {
                app.c.ui.theme = scheme.id.into();
                let th = app.theme();
                assert_eq!(th.bg, scheme.colors.background);
                assert_eq!(th.fg, scheme.colors.foreground);
                assert_eq!(th.accent, scheme.colors.ansi[4]);
                app.paint(&mut frame, false);
                let pixel = |x, y| {
                    let i = ((y * app.extent.width + x) * 4) as usize;
                    &frame[i..i + 3]
                };
                let (ox, oy, _, _) = app.margins();
                assert_eq!(pixel(ox + app.cell.0, oy), [0; 3]);
                let fill = mix(th.bar, th.accent, 0.3);
                assert_eq!(pixel(x + w / 2, y + h / 2), fill);
                assert_eq!(pixel(hx + hw / 2, hy + hh / 2), th.hover);
                assert_eq!(pixel(hx + hw / 2, hy + 3 * scale), th.bar);
                assert_eq!(pixel(hx + 2 * scale, hy + 4 * scale), th.bar);

                // Walk the whole seam, including the hovered tab and buttons.
                let edge = |p, depth| match side {
                    "left" => pixel(x + w - 1 - depth, p),
                    "right" => pixel(x + depth, p),
                    "bottom" => pixel(p, y + depth),
                    _ => pixel(p, y + h - 1 - depth),
                };
                let (active, total) = if bar.vertical {
                    (h, bar.area.3)
                } else {
                    (w, bar.area.2)
                };
                for p in 0..total {
                    let expected = if p < scale || p >= total - scale {
                        automatic_window_border(app.c.colors.background, app.focused)
                    } else if p < active {
                        th.accent
                    } else {
                        th.border
                    };
                    assert_eq!(edge(p, 0), expected);
                }
                assert_eq!(edge(active / 2, 3 * scale - 1), th.accent);
                assert_eq!(edge(active / 2, 3 * scale), fill);
                assert_eq!(edge(active + active / 2, scale - 1), th.border);
                assert_eq!(edge(active + active / 2, scale), th.bar);
                if side == "right" {
                    assert_eq!(pixel(x + 6 * scale, y + h / 2), dialog::COLORS[1]);
                }
            }
        }
    }
}
#[test]
fn order() {
    let mut v: Vec<_> = (1..=20).collect();
    reorder(&mut v, 19, 0);
    assert_eq!(&v[..3], &[20, 1, 2]);
}

#[test]
fn window_controls_leave_a_drag_area_and_menu_on_every_side() {
    let mut tabs = Config::safe().tabs;
    let sizes = Sizes {
        controls: true,
        ..SIZES
    };
    for side in ["top", "bottom", "left", "right"] {
        tabs.position = side.into();
        for count in [1, 100] {
            let bar = layout(&tabs, Rect(0, 20, 803, 503), sizes, count, 5);
            let slot = |hit| bar.slots.iter().find(|(h, _)| *h == hit).unwrap().1;
            for control in [Control::Minimize, Control::Maximize, Control::Close] {
                let Rect(x, y, w, h) = slot(Hit::Window(control));
                for p in [(x, y), (x + w - 1, y + h - 1)] {
                    assert!(bar.area.contains(p));
                    assert_eq!(bar.slots.iter().filter(|(_, r)| r.contains(p)).count(), 1);
                }
            }
            let Rect(x, y, w, h) = slot(Hit::Menu);
            let blank = if bar.vertical {
                (x + w / 2, y - h / 2)
            } else {
                (x - w / 2, y + h / 2)
            };
            assert!(bar.area.contains(blank));
            assert!(!bar.slots.iter().any(|(_, r)| r.contains(blank)));
            assert_eq!(bar.slots.iter().any(|(h, _)| *h == Hit::More), count > 1);
        }
        let narrow = layout(&tabs, Rect(0, 0, 15, 12), sizes, 100, 7);
        assert_eq!(narrow.slots.len(), 1);
        assert_eq!(narrow.slots[0].0, Hit::Menu);
    }
}
#[cfg(all(test, target_os = "linux"))]
#[test]
fn activity_marks_differ_without_relying_on_color() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::fixture(dir.path().join("test.toml"), "exec cat");
    let mut fonts = std::mem::take(&mut app.fonts);
    let mut th = app.theme();
    (th.accent, th.warn, th.danger) = ([255; 3], [255; 3], [255; 3]);
    for ch in [16, 22, 44] {
        let mut shapes = vec![];
        for activity in [Activity::Output, Activity::Bell, Activity::Ended] {
            let mut buf = vec![0; 64 * 64 * 4];
            let mut canvas = Canvas {
                buf: &mut buf,
                bgra: false,
                width: 64,
                height: 64,
                cw: ch / 2,
                ch,
                dpi: 1.,
                fonts: &mut fonts,
                font: &app.c.font,
            };
            draw_activity(&mut canvas, 4, 32, activity, &th);
            // The label starts one and a half cells further on.
            let lit = |x: usize, y: usize| buf[(y * 64 + x) * 4] != 0;
            assert!((0..64).all(|y| (4 + ch as usize * 3 / 4..64).all(|x| !lit(x, y))));
            let area = (0..64 * 64).filter(|i| lit(i % 64, i / 64)).count();
            assert!(area >= 12, "{activity:?} at {ch}");
            assert!(!shapes.contains(&buf));
            shapes.push(buf);
        }
    }
}
#[cfg(all(test, target_os = "linux"))]
#[test]
fn tooltips_wait_once_and_only_for_tabs_that_hide_something() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::fixture(dir.path().join("test.toml"), "exec cat");
    let long = "production database console";
    for title in [long, "sh", "mail"] {
        let command = app.active().command.clone();
        let tab = Tab::spawn(&app.c, app.size, app.wake.clone(), title.into(), command);
        app.tabs.push(tab);
    }
    app.tabs[3].activity = Activity::Bell;
    app.extent = PhysicalSize::new(880, 420);
    let mut frame = vec![0; 880 * 420 * 4];
    for side in ["top", "bottom", "left", "right"] {
        app.c.tabs.position = side.into();
        let over = |app: &mut App, i: usize| {
            let Rect(x, y, _, h) = app.bar().slots[i].1;
            app.move_pointer((x + 30, y + h / 2));
        };
        over(&mut app, 1);
        let mut next = None;
        app.tip_tick(&mut next);
        assert!(next.is_some() && !app.tip.as_ref().unwrap().shown);
        app.tip.as_mut().unwrap().due = Instant::now();
        app.dirty = false;
        let mut next = None;
        app.tip_tick(&mut next);
        assert!(app.dirty && next.is_none());
        assert_eq!(app.tip_lines(1)[0], format!("[2] {long}"));
        app.paint(&mut frame, false);
        let Rect(x, y, w, h) = app.frame.overlays[5];
        assert!(w > 0 && x + w <= 880 && y + h <= 420);
        let Rect(bx, by, bw, bh) = app.bar().area;
        assert!(
            x >= bx + bw || x + w <= bx || y >= by + bh || y + h <= by,
            "{side}"
        );
        // The next tab with something to say follows at once.
        over(&mut app, 3);
        assert_eq!(app.tip_lines(3), ["[4] mail", "Bell"]);
        assert!(app.tip.as_ref().unwrap().shown);
        // Nothing is hidden here, so there is no tooltip and no wakeup.
        over(&mut app, 2);
        let mut next = None;
        app.tip_tick(&mut next);
        assert!(app.tip.is_none() && next.is_none());
        app.paint(&mut frame, false);
        assert_eq!(app.frame.overlays[5], Rect::default());
        // A menu over the bar takes the tooltip away.
        over(&mut app, 1);
        app.popup(8, 200, 100);
        app.tip_tick(&mut next);
        assert!(app.tip.is_none() && next.is_none());
        app.menu = None;
        app.move_pointer((440, 210));
    }
}

#[cfg(all(test, target_os = "linux"))]
#[test]
fn sync_marks_outer_edges_and_menu_without_changing_existing_tab_art_or_layout() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::fixture(dir.path().join("test.toml"), "exec cat");
    for _ in 1..3 {
        let command = app.active().command.clone();
        app.tabs.push(Tab::spawn(
            &app.c,
            app.size,
            app.wake.clone(),
            "sh".into(),
            command,
        ));
    }
    app.tabs[1].activity = Activity::Bell;
    app.tabs[1].color = 2;
    app.extent = PhysicalSize::new(880, 420);
    let mut off = vec![0; 880 * 420 * 4];
    let mut on = off.clone();
    for side in ["top", "bottom", "left", "right"] {
        app.c.tabs.position = side.into();
        app.act("sync_off");
        app.paint(&mut off, false);
        let slots = app.bar().slots;
        app.set_sync(SyncInput::Selected([app.tabs[0].id, app.tabs[1].id].into()));
        app.paint(&mut on, false);
        assert_eq!(app.bar().slots, slots);
        assert!(app.tip_lines(1).iter().any(|l| l == "Synced tabs · 2"));
        for (hit, Rect(x, y, w, h)) in slots {
            let mut orange = 0;
            for dy in 0..h {
                for dx in 0..w {
                    let i = (((y + dy) * 880 + x + dx) * 4) as usize;
                    let changed = off[i..i + 3] != on[i..i + 3];
                    let outside = match side {
                        "top" => dy < 3,
                        "bottom" => dy + 3 >= h,
                        "left" => dx < 3,
                        _ => dx + 3 >= w,
                    };
                    if changed {
                        assert!(hit == Hit::Menu || outside, "{side} {hit:?} {dx} {dy}");
                        orange += usize::from(on[i..i + 3] == SYNC_ORANGE);
                    }
                }
            }
            assert_eq!(
                orange > 0,
                matches!(hit, Hit::Tab(0 | 1) | Hit::Menu),
                "{side} {hit:?}"
            );
        }
    }
}
