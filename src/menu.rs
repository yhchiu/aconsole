use super::*;
pub const PANEL: Rgb = [35, 44, 58];
pub const HEAD: [(&str, &str); 6] = [
    ("File", "檔案"),
    ("Edit", "編輯"),
    ("View", "檢視"),
    ("Tabs", "分頁"),
    ("Settings", "設定"),
    ("Help", "說明"),
];
pub struct Menu {
    pub id: u64,
    pub root: usize,
    pub x: u32,
    pub y: u32,
    pub at: usize,
    pub parent: Option<(usize, usize)>,
    pub items: Vec<String>,
}
fn entries(n: usize, c: &Config) -> Vec<String> {
    match n {
        0 => "new_tab profiles close_tab",
        1 | 9 => "copy formats paste select_all search copy_screen copy_tab clear_scrollback",
        10 => "copy_plain copy_ansi copy_html",
        8 => "new_tab rename_tab set_tab_color copy_screen copy_tab close_tab close_other_tabs",
        3 => "previous_tab next_tab numbers rename_tab set_tab_color close_other_tabs",
        6 => {
            return c
                .profiles
                .keys()
                .map(|k| format!("new_tab_profile.{k}"))
                .collect();
        }
        7 => return (1..=19).map(|i| format!("select_tab.{i}")).collect(),
        2 => "zoom_in zoom_out zoom_reset fullscreen",
        4 => "settings show_config_path toggle_passthrough",
        5 => "diagnostics about",
        _ => "",
    }
    .split_whitespace()
    .map(String::from)
    .collect()
}
impl Menu {
    fn layout(&self, ext: PhysicalSize<u32>, cw: u32, ch: u32) -> (u32, u32, u32, usize, usize) {
        let width = (cw * 46).min(ext.width);
        let count = self
            .items
            .len()
            .min((ext.height / ch).saturating_sub(1).max(1) as usize);
        (
            self.x.min(ext.width - width),
            self.y.min(ext.height.saturating_sub(count as u32 * ch)),
            width,
            self.at.saturating_sub(count.saturating_sub(1)),
            count,
        )
    }
}
impl App {
    pub fn enabled(&self, k: &str) -> bool {
        if k == "profiles" && self.c.profiles.is_empty()
            || ordinal(k).is_some_and(|i| i >= self.tabs.len())
        {
            return false;
        }
        let t = self.active();

        aconsole::action::Action::new(self.menu.as_ref().map_or(t.id, |m| m.id), k).enabled(
            t.id,
            self.tabs.len(),
            selection::range(&t.screen).is_some(),
            t.budget.used > 0,
        )
    }
    pub fn popup(&mut self, n: usize, x: u32, y: u32) {
        let items = entries(n, &self.c);
        let at = items.iter().position(|k| self.enabled(k)).unwrap_or(0);
        self.menu = Some(Menu {
            id: self.active().id,
            root: n,
            x,
            y,
            items,
            at,
            parent: None,
        });
        self.dirty = true
    }
    pub fn heading(&mut self, n: usize) {
        self.popup(n, n as u32 * 9 * self.cell.0, self.cell.1)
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
            "right" | "enter"
                if m.items
                    .get(m.at)
                    .is_some_and(|a| matches!(a.as_str(), "profiles" | "numbers" | "formats")) =>
            {
                let n = match m.items[m.at].as_str() {
                    "profiles" => 6,
                    "numbers" => 7,
                    _ => 10,
                };
                if !self.enabled(&m.items[m.at]) {
                    self.menu = Some(m);
                    return;
                }
                self.popup(n, m.x, m.y);
                self.menu.as_mut().unwrap().parent = Some((m.root, m.at));
                return;
            }
            "escape" | "left" if m.parent.is_some() => {
                let (n, at) = m.parent.unwrap();
                self.popup(n, m.x, m.y);
                self.menu.as_mut().unwrap().at = at;
                return;
            }
            "escape" => return,
            "left" | "right" if m.root < 6 => {
                self.heading((m.root + if k == "left" { 5 } else { 1 }) % 6);
                return;
            }
            "up" | "down" => {
                let len = m.items.len();
                for _ in 0..len {
                    m.at = (m.at + if k == "up" { len - 1 } else { 1 }) % len;
                    if self.enabled(&m.items[m.at]) {
                        break;
                    }
                }
            }
            "enter" => {
                if let Some(a) = m.items.get(m.at)
                    && self.enabled(a)
                {
                    self.act(a);
                    return;
                }
            }
            _ => (),
        }
        self.menu = Some(m)
    }
    pub fn click(&mut self, button: MouseButton, down: bool) {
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
                if std::mem::take(&mut self.selecting) {
                    self.auto_copy()
                }
            }
            if button == MouseButton::Left && self.drag.is_some() {
                self.drop_tab();
                return;
            }
            return;
        }
        let (x, y) = self.pointer;
        let (cw, ch) = self.cell;
        if y < ch && (self.c.ui.show_menu_bar || self.menu.as_ref().is_some_and(|m| m.root < 6)) {
            let n = (x / (9 * cw)) as usize;
            if n < 6 {
                self.heading(n)
            } else {
                self.menu = None;
                self.dirty = true
            }
            return;
        }
        if let Some(m) = &mut self.menu {
            let (left, top, w, start, count) = m.layout(self.extent, cw, ch);
            if button == MouseButton::Left
                && x >= left
                && x < left + w
                && y >= top
                && y < top + ch * count as u32
            {
                m.at = start + ((y - top) / ch) as usize;
                self.navigate("enter")
            } else {
                self.menu = None;
                self.dirty = true
            }
        } else {
            if self.bar().area.contains(self.pointer) {
                return self.bar_click(button);
            }
            self.press(button)
        }
    }
    pub fn draw_menu(&self, c: &mut Canvas) {
        let (cw, ch) = self.cell;
        if self.c.ui.show_menu_bar || self.menu.as_ref().is_some_and(|m| m.root < 6) {
            c.rect(0, 0, c.width, ch, PANEL);
            for (i, (en, zh)) in HEAD.iter().enumerate() {
                let x = i as u32 * cw * 9;
                if self.menu.as_ref().is_some_and(|m| m.root == i) {
                    c.rect(x, 0, 9 * cw, ch, ACTIVE)
                }
                c.text(x + cw, 0, self.lang.tr(en, zh), FG);
            }
        }
        if let Some(m) = &self.menu {
            let (x, y, w, start, count) = m.layout(self.extent, cw, ch);
            for (i, k) in m.items.iter().enumerate().skip(start).take(count) {
                let top = y + (i - start) as u32 * ch;
                c.rect(x, top, w, ch, if i == m.at { ACTIVE } else { PANEL });
                let color = if self.enabled(k) { FG } else { [133, 141, 155] };
                let key = self.c.shortcut(k, self.active().pass);
                c.text(x + cw, top, &self.c.label(k, self.lang), color);
                c.text(
                    x + w.saturating_sub((key.len() + 2) as u32 * cw),
                    top,
                    &key,
                    color,
                );
            }
        }
    }
}
#[test]
fn clamp() {
    let m = Menu {
        id: 1,
        root: 2,
        x: 600,
        y: 200,
        at: 0,
        parent: None,
        items: entries(2, &Config::safe()),
    };
    assert_eq!(
        m.layout(PhysicalSize::new(600, 200), 10, 20),
        (140, 120, 460, 0, 4)
    );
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
    for i in 0..=10 {
        for k in entries(i, &c) {
            assert!(!c.label(&k, Lang(true)).is_empty())
        }
    }
}

#[test]
fn preferences_leave_profile_shortcuts_available() {
    let c =
        Config::parse("[profiles.demo]\nprogram='sh'\n[keys.new_tab_profile]\ndemo='Ctrl+Shift+P'")
            .unwrap();
    assert!(entries(4, &c).iter().any(|s| s == "settings"));
    assert_eq!(c.shortcut("settings", false), "");
    assert_eq!(c.shortcut("new_tab_profile.demo", false), "ctrl+shift+p");
    let c = Config::parse("[keys]\nsettings='F9'").unwrap();
    assert_eq!(c.bindings["f9"], "settings");
}
