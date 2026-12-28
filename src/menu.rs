use super::*;
use bar::Rect;
pub const HEAD: [(&str, &str); 6] = [
    ("File", "檔案"),
    ("Edit", "編輯"),
    ("View", "檢視"),
    ("Tabs", "分頁"),
    ("Settings", "設定"),
    ("Help", "說明"),
];
/// The menu opened from the ☰ button.
pub const PANEL: usize = 11;
pub const SYNC_INPUT: usize = 12;
/// One open list: the root menu or a submenu cascading from it.
pub struct Level {
    pub items: Vec<String>,
    pub at: usize,
    /// Anchor point; the list opens below and to the right of it unless
    /// `up` or `left` say it grows the other way.
    pub x: u32,
    pub y: u32,
    pub up: bool,
    pub left: bool,
}
pub struct Menu {
    pub id: u64,
    pub root: usize,
    pub levels: Vec<Level>,
}
impl Menu {
    pub fn panel(&self) -> bool {
        self.root == PANEL
    }
    pub fn at_menu_button(&self) -> bool {
        matches!(self.root, PANEL | SYNC_INPUT)
    }
    fn top(&self) -> &Level {
        self.levels.last().unwrap()
    }
    fn top_mut(&mut self) -> &mut Level {
        self.levels.last_mut().unwrap()
    }
}
fn entries(n: usize, c: &Config) -> Vec<String> {
    match n {
        0 => "new_tab profiles - close_tab",
        1 | 9 => "copy formats paste snippets save_snippet - select_all search - copy_screen copy_tab - clear_scrollback",
        10 => "copy_plain copy_ansi copy_html",
        8 => "new_tab rename_tab set_tab_color - copy_screen copy_tab - close_tab close_other_tabs",
        3 => "previous_tab next_tab tab_list sync_input - rename_tab set_tab_color - close_other_tabs",
        SYNC_INPUT => "sync_off sync_all sync_selected",
        6 => {
            return c
                .profiles
                .keys()
                .map(|k| format!("new_tab_profile.{k}"))
                .collect();
        }
        2 => "zoom_in zoom_out zoom_reset - fullscreen",
        4 => "settings show_config_path - toggle_passthrough",
        5 => "diagnostics - about",
        PANEL => {
            "new_tab profiles menu_tabs close_tab sync_input - copy paste search snippets menu_edit - zoom fullscreen \
             - settings show_config_path toggle_passthrough - diagnostics about"
        }
        _ => "",
    }
    .split_whitespace()
    .map(String::from)
    .collect()
}
fn submenu(k: &str) -> Option<usize> {
    Some(match k {
        "profiles" => 6,
        "formats" => 10,
        "menu_edit" => 1,
        "menu_tabs" => 3,
        "sync_input" => SYNC_INPUT,
        _ => return None,
    })
}
/// Where a level is drawn: its box and the rows that fit in it.
pub struct Place {
    pub area: Rect,
    /// Item index and its row; separators included.
    pub rows: Vec<(usize, Rect)>,
}
impl App {
    pub fn row_height(&self) -> u32 {
        self.cell.1 + self.px(8.)
    }
    fn sep_height(&self) -> u32 {
        self.px(9.)
    }
    fn menu_label(&self, k: &str) -> String {
        let label = self.c.label(k, self.lang);
        if k == "sync_input" && self.sync_input != SyncInput::Off {
            let count = self.sync_count();
            if self.sync_input.member(self.active()) {
                format!("{label} ({count})")
            } else {
                let paused = self.lang.tr("paused", "暫停");
                format!("{label} ({count} · {paused})")
            }
        } else {
            label
        }
    }
    fn level_width(&self, l: &Level) -> u32 {
        let cw = self.cell.0;
        let widest = l
            .items
            .iter()
            .map(|k| {
                let extra = if k == "zoom" {
                    13
                } else {
                    let key = self.c.shortcut_label(k, self.active().pass);
                    let arrow = if !key.is_empty() && submenu(k).is_some() {
                        2
                    } else {
                        0
                    };
                    cells(&key) + arrow + 3
                };
                cells(&self.menu_label(k)) + extra + 5
            })
            .max()
            .unwrap_or(0);
        (widest.max(22) * cw).min(self.extent.width)
    }
    pub fn place(&self, l: &Level) -> Place {
        let ext = self.extent;
        let pad = self.px(5.);
        let (rh, sh) = (self.row_height(), self.sep_height());
        let size = |k: &String| if k == "-" { sh } else { rh };
        let w = self.level_width(l);
        let full: u32 = l.items.iter().map(size).sum::<u32>() + 2 * pad;
        let room = ext.height.saturating_sub(self.px(8.)).max(rh + 2 * pad);
        let h = full.min(room);
        // Scroll just enough to keep the current item in view.
        let mut start = 0;
        let fits = |start: usize| {
            let mut used = 2 * pad;
            let mut last = start;
            for (i, k) in l.items.iter().enumerate().skip(start) {
                used += size(k);
                if used > h {
                    break;
                }
                last = i;
            }
            last
        };
        while start < l.at && fits(start) < l.at {
            start += 1
        }
        let x = if l.left { l.x.saturating_sub(w) } else { l.x };
        let y = if l.up { l.y.saturating_sub(h) } else { l.y };
        let x = x.min(ext.width.saturating_sub(w));
        let y = y.min(ext.height.saturating_sub(h));
        let mut rows = vec![];
        let mut top = y + pad;
        for (i, k) in l.items.iter().enumerate().skip(start) {
            let s = size(k);
            if top + s > y + h - pad {
                break;
            }
            rows.push((i, Rect(x, top, w, s)));
            top += s
        }
        Place {
            area: Rect(x, y, w, h),
            rows,
        }
    }
    /// Menu bar headings, sized to their labels.
    pub fn headings(&self) -> Vec<Rect> {
        let (cw, h) = (self.cell.0, self.menu_bar());
        let mut x = self.px(6.);
        HEAD.iter()
            .map(|(en, zh)| {
                let w = (cells(self.lang.tr(en, zh)) + 2) * cw;
                let r = Rect(x, 0, w, h);
                x += w;
                r
            })
            .collect()
    }
    fn heading_bar(&self) -> bool {
        self.c.ui.show_menu_bar || self.menu.as_ref().is_some_and(|m| m.root < 6)
    }
    pub fn enabled(&self, k: &str) -> bool {
        if k == "-" || k == "profiles" && self.c.profiles.is_empty() {
            return false;
        }
        if matches!(k, "menu_edit" | "menu_tabs" | "zoom") {
            return true;
        }
        let t = self.active();

        aconsole::action::Action::new(self.menu.as_ref().map_or(t.id, |m| m.id), k).enabled(
            t.id,
            self.tabs.len(),
            selection::range(&t.screen).is_some(),
            t.budget.used > 0,
        )
    }
    fn checked(&self, k: &str) -> bool {
        match k {
            "fullscreen" => self
                .window
                .as_ref()
                .is_some_and(|w| w.fullscreen().is_some()),
            "sync_off" => self.sync_input == SyncInput::Off,
            "sync_all" => self.sync_input == SyncInput::All,
            "sync_selected" => matches!(self.sync_input, SyncInput::Selected(_)),
            "diagnostics" => self.stats.next.is_some(),
            "toggle_passthrough" => self.active().pass,
            _ => false,
        }
    }
    fn level(&self, n: usize, x: u32, y: u32, up: bool, left: bool) -> Level {
        let items = entries(n, &self.c);
        let at = items.iter().position(|k| self.enabled(k)).unwrap_or(0);
        Level {
            items,
            at,
            x,
            y,
            up,
            left,
        }
    }
    pub fn popup(&mut self, n: usize, x: u32, y: u32) {
        self.open(n, x, y, false, false)
    }
    fn open(&mut self, n: usize, x: u32, y: u32, up: bool, left: bool) {
        if matches!(n, 6 | 8 | 9) && self.sequence.as_ref().is_some_and(|s| s.menus.is_some()) {
            self.start_timing(true);
        }
        let l = self.level(n, x, y, up, left);
        self.menu = Some(Menu {
            id: self.active().id,
            root: n,
            levels: vec![l],
        });
        self.cancel_frame_input();
        self.hover_hit = None;
        self.dirty = true
    }
    pub fn heading(&mut self, n: usize) {
        let r = self.headings()[n];
        let y = self.menu_bar().max(self.cell.1);
        self.popup(n, r.0, y)
    }
    /// Open the ☰ panel next to its button, or close it when already open.
    pub fn open_panel(&mut self) {
        if self.menu.as_ref().is_some_and(Menu::panel) {
            self.menu = None;
            self.dirty = true;
            return;
        }
        self.open_at_menu_button(PANEL);
    }
    pub fn open_at_menu_button(&mut self, root: usize) {
        let bar = self.bar();
        let Some(&(_, Rect(x, y, w, h))) = bar.slots.iter().find(|(h, _)| *h == bar::Hit::Menu)
        else {
            return;
        };
        let gap = self.px(4.);
        match self.c.tabs.position.as_str() {
            "bottom" => self.open(root, x + w, y.saturating_sub(gap), true, true),
            "left" => self.open(root, x + w + gap, y + h, true, false),
            "right" => self.open(root, x.saturating_sub(gap), y + h, true, true),
            _ => self.open(root, x + w, y + h + gap, false, true),
        }
    }
    pub fn show_menu(&mut self) {
        if self.c.ui.show_menu_bar {
            self.heading(0)
        } else {
            self.open_panel()
        }
    }
    /// Open the submenu of the current item of the deepest level.
    fn cascade(&mut self, m: &mut Menu) -> bool {
        let l = m.top();
        let Some(k) = l.items.get(l.at) else {
            return false;
        };
        let Some(n) = submenu(k) else { return false };
        if !self.enabled(k) {
            return true;
        }
        let place = self.place(l);
        let Some(&(_, row)) = place.rows.iter().find(|(i, _)| *i == l.at) else {
            return true;
        };
        let pad = self.px(5.);
        let mut child = self.level(n, 0, row.1.saturating_sub(pad), false, false);
        let w = self.level_width(&child);
        let Rect(px, _, pw, _) = place.area;
        if px + pw + w <= self.extent.width || px < w {
            child.x = px + pw - self.px(2.);
        } else {
            child.x = px + self.px(2.);
            child.left = true;
        }
        m.levels.push(child);
        true
    }
    /// Move the panel's current item to the first one of the next or previous group.
    fn jump_group(&self, l: &mut Level, forward: bool) {
        let starts: Vec<usize> = (0..l.items.len())
            .filter(|&i| l.items[i] != "-" && (i == 0 || l.items[i - 1] == "-"))
            .collect();
        let group = starts.iter().rposition(|&s| s <= l.at).unwrap_or(0);
        let len = starts.len();
        for step in 1..=len {
            let g = (group + if forward { step } else { len * step - step }) % len;
            let end = starts.get(g + 1).copied().unwrap_or(l.items.len());
            if let Some(i) = (starts[g]..end).find(|&i| self.enabled(&l.items[i])) {
                l.at = i;
                return;
            }
        }
    }
    pub fn navigate(&mut self, k: &str) {
        let Some(mut m) = self.menu.take() else {
            return;
        };
        self.dirty = true;
        if m.id != self.active().id {
            return;
        }
        match k {
            "right" | "enter" if self.cascade(&mut m) => {}
            "escape" | "left" if m.levels.len() > 1 => {
                m.levels.pop();
            }
            "escape" => return,
            "left" | "right" if m.root < 6 => {
                self.heading((m.root + if k == "left" { 5 } else { 1 }) % 6);
                return;
            }
            "left" | "right" if m.panel() => {
                let mut l = m.levels.pop().unwrap();
                self.jump_group(&mut l, k == "right");
                m.levels.push(l);
            }
            "up" | "down" => {
                let enabled: Vec<bool> = m.top().items.iter().map(|k| self.enabled(k)).collect();
                let l = m.top_mut();
                let len = l.items.len();
                for _ in 0..len {
                    l.at = (l.at + if k == "up" { len - 1 } else { 1 }) % len;
                    if enabled[l.at] {
                        break;
                    }
                }
            }
            "enter" => {
                let l = m.top();
                if let Some(a) = l.items.get(l.at).cloned()
                    && self.enabled(&a)
                {
                    if a == "zoom" {
                        self.act("zoom_reset");
                        self.menu = Some(m);
                        return;
                    }
                    self.act(&a);
                    return;
                }
            }
            _ => (),
        }
        self.menu = Some(m)
    }
    /// The deepest open level under the pointer and the item row there.
    fn under(&self) -> Option<(usize, Option<(usize, Rect)>)> {
        let m = self.menu.as_ref()?;
        m.levels.iter().enumerate().rev().find_map(|(d, l)| {
            let p = self.place(l);
            p.area.contains(self.pointer).then(|| {
                (
                    d,
                    p.rows.into_iter().find(|(_, r)| r.contains(self.pointer)),
                )
            })
        })
    }
    /// The three parts of the zoom row: zoom out, the reset label, zoom in.
    fn zoom_zones(&self, row: Rect) -> [(Rect, &'static str); 3] {
        let (cw, _) = self.cell;
        let Rect(x, y, w, h) = row;
        let right = x + w - cw;
        let plus = Rect(right - 3 * cw, y, 3 * cw, h);
        let pct = Rect(plus.0 - 6 * cw, y, 6 * cw, h);
        let minus = Rect(pct.0 - 3 * cw, y, 3 * cw, h);
        [(minus, "zoom_out"), (pct, "zoom_reset"), (plus, "zoom_in")]
    }
    /// Track the pointer over open menus: highlight, cascade and switch headings.
    pub fn menu_hover(&mut self) {
        let Some(m) = self.menu.take() else {
            return;
        };
        if m.root < 6
            && self.pointer.1 < self.menu_bar().max(1)
            && let Some(n) = self
                .headings()
                .iter()
                .position(|r| r.contains(self.pointer))
            && n != m.root
        {
            return self.heading(n);
        }
        let before = (m.levels.len(), m.top().at, self.hover_hit);
        self.menu = Some(m);
        let under = self.under();
        let mut m = self.menu.take().unwrap();
        if let Some((d, Some((i, _)))) = under {
            let k = m.levels[d].items[i].clone();
            if self.enabled(&k) && (m.levels[d].at != i || m.levels.len() == d + 1) {
                m.levels.truncate(d + 1);
                m.levels[d].at = i;
                self.cascade(&mut m);
            }
        }
        if before != (m.levels.len(), m.top().at, self.hover_hit) {
            self.dirty = true
        }
        // Repaint the zoom controls as the pointer moves between them.
        self.dirty |=
            under.is_some_and(|(d, r)| r.is_some_and(|(i, _)| m.levels[d].items[i] == "zoom"));
        self.menu = Some(m)
    }
    pub fn click(&mut self, button: MouseButton, down: bool) {
        if !down && button == MouseButton::Left && (self.frame_release() || self.stats_release()) {
            return;
        }
        if !down && self.local_button == Some(button) {
            self.local_button = None;
            return;
        }
        if !down && self.report.is_some_and(|(b, _, _)| b == button) {
            self.release_mouse();
            return;
        }
        if self.dialog.is_some() {
            if down && button == MouseButton::Left {
                self.dialog_click()
            }
            return;
        }
        if !down {
            if button == MouseButton::Left {
                self.scrubbing = false;
                if self.stop_selecting() {
                    self.auto_copy()
                }
            }
            if button == MouseButton::Left && self.drag.is_some() {
                self.drop_tab();
                return;
            }
            return;
        }
        if self.menu.is_some() {
            return self.menu_click(button);
        }
        if self.list.is_some() {
            return self.list_click(button);
        }
        if button == MouseButton::Left && self.begin_resize() {
            return;
        }
        if self.heading_bar() && self.pointer.1 < self.menu_bar() {
            if let Some(n) = self
                .headings()
                .iter()
                .position(|r| r.contains(self.pointer))
            {
                self.heading(n)
            }
            return;
        }
        if self.bar().area.contains(self.pointer) {
            return self.bar_click(button);
        }
        self.frame.last_click = None;
        self.press(button)
    }
    fn menu_click(&mut self, button: MouseButton) {
        self.dirty = true;
        match self.under() {
            Some((d, Some((i, row)))) if button == MouseButton::Left => {
                let mut m = self.menu.take().unwrap();
                m.levels.truncate(d + 1);
                m.levels[d].at = i;
                let k = m.levels[d].items[i].clone();
                if k == "zoom" {
                    if let Some((_, a)) = self
                        .zoom_zones(row)
                        .into_iter()
                        .find(|(r, _)| r.contains(self.pointer))
                    {
                        self.act(a)
                    }
                    self.menu = Some(m);
                    return;
                }
                if !self.enabled(&k) {
                    self.menu = Some(m);
                    return;
                }
                self.menu = Some(m);
                self.navigate("enter")
            }
            // Clicks on an open menu's frame or a separator keep it open.
            Some(_) => (),
            None => {
                let panel = self.menu.as_ref().is_some_and(Menu::panel);
                let heading = self.heading_bar() && self.pointer.1 < self.menu_bar();
                self.menu = None;
                if heading
                    && let Some(n) = self
                        .headings()
                        .iter()
                        .position(|r| r.contains(self.pointer))
                {
                    return self.heading(n);
                }
                // A click on ☰ closes its panel instead of opening it again.
                if !panel
                    && self.bar().area.contains(self.pointer)
                    && self.hit() == Some(bar::Hit::Menu)
                {
                    self.open_panel()
                }
            }
        }
    }
    pub fn draw_menu(&self, c: &mut Canvas) {
        let th = self.theme();
        let (cw, ch) = self.cell;
        if self.heading_bar() {
            let h = self.menu_bar().max(ch);
            c.rect(0, 0, c.width, h, th.bar);
            c.rect(
                0,
                h - self.px(1.).max(1),
                c.width,
                self.px(1.).max(1),
                th.border,
            );
            for (i, (r, (en, zh))) in self.headings().into_iter().zip(HEAD).enumerate() {
                let open = self.menu.as_ref().is_some_and(|m| m.root == i);
                let over =
                    r.contains(self.pointer) && self.menu.as_ref().is_none_or(|m| m.root < 6);
                if open || over {
                    let inset = self.px(3.);
                    c.round(
                        r.0,
                        r.1 + inset,
                        r.2,
                        h.saturating_sub(2 * inset),
                        self.px(5.),
                        if open { th.selection } else { th.hover },
                    )
                }
                c.label(r.0 + cw, 0, h, self.lang.tr(en, zh), th.fg);
            }
        }
        let Some(m) = &self.menu else { return };
        let pass = self.active().pass;
        let deepest = m.levels.len() - 1;
        for (d, l) in m.levels.iter().enumerate() {
            let p = self.place(l);
            let Rect(x, y, w, h) = p.area;
            c.panel([x, y, w, h], self.px(7.), th.raised, th.border, th.dark);
            let rows: Vec<(usize, Rect)> = p.rows;
            for &(i, Rect(rx, ry, rw, rh)) in &rows {
                let k = &l.items[i];
                if k == "-" {
                    c.rect(
                        rx + cw,
                        ry + rh / 2,
                        rw - 2 * cw,
                        self.px(1.).max(1),
                        th.border,
                    );
                    continue;
                }
                let enabled = self.enabled(k);
                let current = i == l.at && enabled;
                if current {
                    let inset = self.px(4.);
                    c.round(
                        rx + inset,
                        ry + 1,
                        rw - 2 * inset,
                        rh - 2,
                        self.px(5.),
                        if d == deepest { th.selection } else { th.hover },
                    )
                }
                let color = if enabled { th.fg } else { th.faint };
                if self.checked(k) {
                    c.check(rx + cw * 3 / 4, ry + rh / 2 - cw / 2, cw, th.accent)
                }
                let label = self.menu_label(k);
                c.label(rx + 2 * cw + cw / 4, ry, rh, &label, color);
                if k == "zoom" {
                    let pct = (self.c.font.size / self.base * 100.).round() as u32;
                    for (r, a) in self.zoom_zones(Rect(rx, ry, rw, rh)) {
                        let over = r.contains(self.pointer);
                        if over {
                            c.round(r.0, r.1 + 3, r.2, r.3 - 6, self.px(4.), th.hover)
                        }
                        let (cx, cy) = (r.0 + r.2 / 2, r.1 + r.3 / 2);
                        let col = if over || current { th.fg } else { th.muted };
                        match a {
                            "zoom_out" => c.rect(cx - cw / 2, cy, cw, self.px(1.5).max(1), col),
                            "zoom_in" => c.plus(cx, cy, cw, col),
                            _ => {
                                let s = format!("{pct}%");
                                c.grid(cx - cells(&s) * cw / 2, r.1, r.3, &s, col)
                            }
                        }
                    }
                    continue;
                }
                let arrow = if submenu(k).is_some() { 2 } else { 0 };
                if arrow != 0 && rw >= arrow * cw {
                    c.label(rx + rw - arrow * cw, ry, rh, "›", color);
                }
                let key = self.c.shortcut_label(k, pass);
                // Keep the label and submenu arrow when a narrow window clips the row.
                if !key.is_empty() && (cells(&label) + cells(&key) + arrow + 5) * cw <= rw {
                    c.grid(
                        rx + rw - (cells(&key) + arrow + 1) * cw - cw / 2,
                        ry,
                        rh,
                        &key,
                        // Secondary text is too weak on the highlight.
                        if current {
                            th.fg
                        } else if enabled {
                            th.muted
                        } else {
                            th.faint
                        },
                    )
                }
            }
            // Mark lists that continue beyond the visible rows.
            if let (Some((first, _)), Some((last, _))) = (rows.first(), rows.last()) {
                if *first > 0 {
                    c.chevron(x + w / 2, y + self.px(4.), cw * 2 / 3, true, th.muted)
                }
                if *last + 1 < l.items.len() {
                    c.chevron(x + w / 2, y + h - self.px(5.), cw * 2 / 3, false, th.muted)
                }
            }
        }
    }
}
#[test]
fn edits() {
    let e = entries(3, &Config::safe());
    assert!(e.iter().any(|s| s == "rename_tab"));
    assert!(e.iter().any(|s| s == "set_tab_color"));
}
#[test]
fn edit_actions() {
    let c = Config::safe();
    assert_eq!(entries(1, &c), entries(9, &c));
    for i in 0..=12 {
        for k in entries(i, &c) {
            if k != "-" {
                assert!(!c.label(&k, Lang(true)).is_empty(), "{k}")
            }
        }
    }
}
#[test]
fn panel_reaches_everything_in_the_headings() {
    let c = Config::safe();
    let mut all: Vec<String> = entries(PANEL, &c);
    for k in entries(PANEL, &c) {
        if let Some(n) = submenu(&k) {
            all.extend(entries(n, &c))
        }
        if k == "zoom" {
            all.extend(["zoom_in", "zoom_out", "zoom_reset"].map(String::from))
        }
    }
    for n in 0..6 {
        for k in entries(n, &c) {
            assert!(all.contains(&k), "{k}")
        }
    }
    // Separators never start, end or double up in a list.
    for n in 0..=12 {
        let e = entries(n, &c);
        assert!(e.first().is_none_or(|k| k != "-") && e.last().is_none_or(|k| k != "-"));
        assert!(e.windows(2).all(|w| w != ["-", "-"]));
    }
}

#[test]
fn sync_shortcuts_are_optional_and_use_normal_key_validation() {
    let c = Config::safe();
    for key in ["sync_input", "sync_off", "sync_all", "sync_selected"] {
        assert_eq!(c.keys[key].as_str(), Some(""));
        assert!(!c.shortcuts.contains_key(key));
    }
    assert!(Config::parse("[keys]\nsync_off='F7'\nsync_all='F7'").is_err());
    let c = Config::parse("[keys]\nsync_input=['Ctrl+Shift+Y', 'F7']").unwrap();
    assert_eq!(c.bindings["f7"], "sync_input");
    assert_eq!(c.shortcut_label("sync_input", false), "Ctrl+Shift+Y");
    assert_eq!(c.shortcut_label("sync_input", true), "(Ctrl+Shift+Y)");
}

#[cfg(target_os = "linux")]
#[test]
fn sync_shortcut_opens_just_the_scope_menu_and_tracks_the_button() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::fixture(dir.path().join("test.toml"), "exec cat");
    app.c = Config::parse("[keys]\nsync_input='F6'").unwrap();
    app.extent = PhysicalSize::new(880, 620);
    app.key("f6", "");
    for (position, up, left) in [
        ("top", false, true),
        ("bottom", true, true),
        ("left", true, false),
        ("right", true, true),
    ] {
        let mut c = app.c.clone();
        c.tabs.position = position.into();
        app.apply_config(c);
        let m = app.menu.as_ref().unwrap();
        assert_eq!(m.root, SYNC_INPUT);
        assert_eq!(m.levels.len(), 1);
        assert_eq!(m.top().items, ["sync_off", "sync_all", "sync_selected"]);
        assert_eq!((m.top().up, m.top().left), (up, left));
    }
    app.key("down", "");
    app.key("enter", "");
    assert!(app.checked("sync_all") && app.menu.is_none());
    app.key("f6", "");
    app.key("escape", "");
    assert!(app.checked("sync_all") && app.menu.is_none());
}

#[test]
fn preferences_leave_profile_shortcuts_available() {
    let c =
        Config::parse("[profiles.demo]\nprogram='sh'\n[keys.new_tab_profile]\ndemo='Ctrl+Shift+P'")
            .unwrap();
    assert!(entries(4, &c).iter().any(|s| s == "settings"));
    assert!(entries(PANEL, &c).iter().any(|s| s == "settings"));
    assert_eq!(c.shortcut("settings", false), "ctrl+shift+comma");
    assert_eq!(c.shortcut("new_tab_profile.demo", false), "ctrl+shift+p");
    let c = Config::parse("[keys]\nsettings='F9'").unwrap();
    assert_eq!(c.bindings["f9"], "settings");
}

#[cfg(target_os = "linux")]
#[test]
fn shortcuts_and_zoom_stay_readable_on_the_highlighted_row() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::fixture(dir.path().join("test.toml"), "exec cat");
    app.extent = PhysicalSize::new(880, 620);
    let mut frame = vec![0; 880 * 620 * 4];
    for scheme in aconsole::scheme::SCHEMES {
        app.c.ui.theme = scheme.id.into();
        app.menu = None;
        app.open_panel();
        let th = app.theme();
        for key in ["new_tab", "zoom"] {
            let l = &mut app.menu.as_mut().unwrap().levels[0];
            l.at = l.items.iter().position(|k| k == key).unwrap();
            let place = app.place(&app.menu.as_ref().unwrap().levels[0]);
            let at = app.menu.as_ref().unwrap().levels[0].at;
            let Rect(x, y, w, h) = place.rows.iter().find(|r| r.0 == at).unwrap().1;
            app.paint(&mut frame, false);
            // The right half holds only the shortcut or the zoom controls.
            let best = (y + 3..y + h - 3)
                .flat_map(|y| (x + w / 2..x + w - app.cell.0).map(move |x| (x, y)))
                .map(|(x, y)| {
                    let p = ((y * 880 + x) * 4) as usize;
                    contrast([frame[p], frame[p + 1], frame[p + 2]], th.selection)
                })
                .fold(1., f32::max);
            assert!(best >= READABLE, "{} {key} {best}", scheme.id);
        }
    }
}

#[cfg(all(test, target_os = "linux"))]
#[test]
fn sync_submenu_reflects_scope_and_paused_count() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::fixture(dir.path().join("test.toml"), "exec cat");
    let cmd = app.active().command.clone();
    app.tabs.push(Tab::spawn(
        &app.c,
        app.size,
        app.wake.clone(),
        "sh".into(),
        cmd,
    ));
    app.extent = PhysicalSize::new(880, 620);
    assert!(app.checked("sync_off"));
    for root in [PANEL, 3] {
        app.popup(root, 0, 0);
        let menu = app.menu.as_mut().unwrap();
        menu.top_mut().at = menu
            .top()
            .items
            .iter()
            .position(|k| k == "sync_input")
            .unwrap();
        app.navigate("right");
        assert_eq!(
            app.menu.as_ref().unwrap().top().items,
            ["sync_off", "sync_all", "sync_selected"]
        );
        app.navigate("down");
        app.navigate("enter");
        assert!(app.checked("sync_all") && app.menu.is_none());
        assert_eq!(app.menu_label("sync_input"), "Copy input to (2)");
        app.set_sync(SyncInput::Selected([app.active().id].into()));
        app.activate(1 - app.index);
        assert_eq!(app.menu_label("sync_input"), "Copy input to (1 · paused)");
        assert!(app.checked("sync_selected"));
    }
}
