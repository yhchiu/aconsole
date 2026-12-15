use super::*;
use aconsole::config::Tabs;
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Hit {
    Tab(usize),
    New,
    Close,
    Menu,
}
#[derive(Default, Clone, Copy)]
pub struct Rect(pub u32, pub u32, pub u32, pub u32);
impl Rect {
    pub fn contains(self, (x, y): (u32, u32)) -> bool {
        x >= self.0 && x < self.0 + self.2 && y >= self.1 && y < self.1 + self.3
    }
}
pub struct Bar {
    pub area: Rect,
    pub slots: Vec<(Hit, Rect)>,
    pub vertical: bool,
}
fn layout(t: &Tabs, Rect(x, y, w, h): Rect, cell: (u32, u32), count: usize, offset: usize) -> Bar {
    let (cw, ch) = cell;
    let v = matches!(t.position.as_str(), "left" | "right");
    let (x, y) = match t.position.as_str() {
        "bottom" => (x, y + h.saturating_sub(ch)),
        "right" => (x + w.saturating_sub(16 * cw), y),
        _ => (x, y),
    };
    let width = if v { (16 * cw).min(w) } else { w };
    let mut b = Bar {
        area: Rect(x, y, width, if v { h } else { ch }),
        vertical: v,
        slots: vec![],
    };
    let total = if v { h } else { w };
    let step = if v { ch } else { 15 * cw };
    let button = if v { ch } else { 3 * cw };
    // Keep the main menu beyond all configurable buttons, even during overflow.
    let len = total.saturating_sub(button);
    let mut pos = 0;
    let mut place = |hit, start, size| {
        b.slots.push((
            hit,
            if v {
                Rect(x, y + start, width, size)
            } else {
                Rect(x + start, y, size, ch)
            },
        ))
    };
    let buttons = [(Hit::New, &t.new_button), (Hit::Close, &t.close_button)];
    let end = len.saturating_sub(
        button
            * buttons
                .iter()
                .filter(|(_, s)| s.visible && s.position == "end")
                .count() as u32,
    );
    for group in ["start", "after_last", "end"] {
        if group == "after_last" {
            for i in offset..count {
                if pos >= end || (v && end - pos < ch) {
                    break;
                }
                place(Hit::Tab(i), pos, step.min(end - pos));
                pos += step
            }
        }
        if group == "end" {
            pos = end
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
impl App {
    pub fn margins(&self) -> (u32, u32, u32, u32) {
        let (x, y) = (16 * self.cell.0, self.cell.1);
        let m = self.c.ui.show_menu_bar as u32 * y;
        match self.c.tabs.position.as_str() {
            "left" => (x, m, x, m),
            "right" => (0, m, x, m),
            "bottom" => (0, m, 0, y + m),
            _ => (0, y + m, 0, y + m),
        }
    }
    pub fn bar(&self) -> Bar {
        let top = self.c.ui.show_menu_bar as u32 * self.cell.1;
        layout(
            &self.c.tabs,
            Rect(
                0,
                top,
                self.extent.width,
                self.extent.height.saturating_sub(top),
            ),
            self.cell,
            self.tabs.len(),
            self.offset,
        )
    }
    pub fn hit(&self) -> Option<Hit> {
        self.bar()
            .slots
            .into_iter()
            .find(|(_, r)| r.contains(self.pointer))
            .map(|(h, _)| h)
    }
    pub fn bar_click(&mut self, b: MouseButton) {
        match (self.hit(), b) {
            (Some(Hit::Tab(i)), MouseButton::Right) => {
                self.activate(i);
                self.popup(8, self.pointer.0, self.pointer.1)
            }
            (Some(Hit::New), MouseButton::Right) => self.popup(6, self.pointer.0, self.pointer.1),
            (Some(Hit::New), MouseButton::Left) => self.act("new_tab"),
            (Some(Hit::Close), MouseButton::Left) => self.act("close_tab"),
            (Some(Hit::Menu), MouseButton::Left) => self.act("show_menu"),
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
    pub fn draw_tabs(&self, c: &mut Canvas) {
        let bar = self.bar();
        debug_assert_eq!(
            bar.vertical,
            matches!(self.c.tabs.position.as_str(), "left" | "right")
        );
        let Rect(x, y, w, h) = bar.area;
        c.rect(x, y, w, h, menu::PANEL);
        for (hit, Rect(x, y, w, h)) in bar.slots {
            let text = match hit {
                Hit::New => " +".into(),
                Hit::Close => " ×".into(),
                Hit::Menu => {
                    // Draw the icon independently of the terminal font's glyphs.
                    let width = (c.cw * 4 / 3).min(w);
                    let gap = (h / 5).min(c.cw / 2).max(1);
                    let stroke = (gap / 2).max(1);
                    let left = x + (w - width) / 2;
                    let top = y + h.saturating_sub(2 * gap + stroke) / 2;
                    for i in 0..3 {
                        c.rect(left, top + i * gap, width, stroke, FG);
                    }
                    continue;
                }
                Hit::Tab(i) => {
                    if i == self.index {
                        c.rect(x, y, w, h, ACTIVE);
                        c.rect(x, y + h - 2, w, 2, [110, 215, 220])
                    }
                    if self.drag.as_ref().is_some_and(|d| d.moved)
                        && Rect(x, y, w, h).contains(self.pointer)
                    {
                        if bar.vertical {
                            c.rect(x, y, w, 3, FG)
                        } else {
                            c.rect(x, y, 3, h, FG)
                        }
                    }
                    if self.tabs[i].color != 0 {
                        c.rect(x, y, 4, h, dialog::COLORS[self.tabs[i].color])
                    }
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
                        " {}{prefix}{}{}",
                        self.tabs[i].activity,
                        if self.tabs[i].pass { "⇢ " } else { "" },
                        self.tabs[i].label()
                    )
                }
            };
            let mut n = 0;
            let label: String = text
                .chars()
                .take_while(|&ch| {
                    n += unicode_width::UnicodeWidthChar::width(ch).unwrap_or(0);
                    n <= w as usize / c.cw as usize
                })
                .collect();
            c.text(x, y, &label, FG)
        }
    }
}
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
                let bar = layout(&t, Rect(0, 0, 800, 500), (10, 20), 2, 0);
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
            let bar = layout(&t, Rect(0, 20, w, h), (10, 20), 100, 7);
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
        if let Some(Hit::Tab(to)) = self.hit()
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
fn order() {
    let mut v: Vec<_> = (1..=20).collect();
    reorder(&mut v, 19, 0);
    assert_eq!(&v[..3], &[20, 1, 2]);
}
