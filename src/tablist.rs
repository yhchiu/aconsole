//! A searchable list of every tab, for when the tab bar can no longer show them.
use super::*;
use bar::{Rect, draw_activity};

#[derive(Default)]
pub struct TabList {
    query: String,
    /// The highlighted tab, by id so that changes to the other tabs cannot move the choice.
    at: Option<u64>,
    /// The first match shown.
    first: usize,
}
/// Where the list is drawn.
struct Place {
    outer: Rect,
    input: Rect,
    /// Tab index and row of the visible matches.
    rows: Vec<(usize, Rect)>,
    /// Whether more matches follow above and below.
    more: (bool, bool),
}
const ROWS: usize = 12;
/// Whether every word of `query` occurs in the tab's number or title.
fn matches(query: &str, number: usize, title: &str) -> bool {
    let text = format!("{number} {}", title.to_lowercase());
    query
        .to_lowercase()
        .split_whitespace()
        .all(|word| text.contains(word))
}
impl App {
    pub fn open_tab_list(&mut self) {
        self.cancel_frame_input();
        self.menu = None;
        self.hover_hit = None;
        self.list = Some(TabList {
            at: Some(self.active().id),
            ..Default::default()
        });
        self.show_choice();
        self.dirty = true;
    }
    fn listed(&self, list: &TabList) -> Vec<usize> {
        (0..self.tabs.len())
            .filter(|&i| matches(&list.query, i + 1, self.tabs[i].label()))
            .collect()
    }
    /// Position of the highlighted tab among the matches. The first one steps in
    /// when the tab was closed or no longer matches.
    fn choice(&self, list: &TabList, found: &[usize]) -> usize {
        found
            .iter()
            .position(|&i| Some(self.tabs[i].id) == list.at)
            .unwrap_or(0)
    }
    fn place_list(&self, list: &TabList, found: &[usize]) -> Place {
        let (cw, ch) = self.cell;
        let (ox, oy, _, _) = self.margins();
        let (width, height) = (self.size.0 as u32 * cw, self.size.1 as u32 * ch);
        let w = (64 * cw).min(width);
        let (pad, gap) = (self.px(8.), self.px(6.));
        let (x, y) = (ox + (width - w) / 2, oy + gap);
        let input = Rect(x + pad, y + pad, w - 2 * pad, ch + self.px(10.));
        let row = self.row_height();
        let top = input.1 + input.3 + gap;
        let room = (oy + height).saturating_sub(top + pad + gap) / row;
        let shown = found.len().clamp(1, ROWS).min((room as usize).max(1));
        let first = list.first.min(found.len().saturating_sub(shown));
        let rows = (found.iter().skip(first).take(shown).enumerate())
            .map(|(i, &tab)| (tab, Rect(x, top + i as u32 * row, w, row)))
            .collect();
        Place {
            outer: Rect(x, y, w, top + shown as u32 * row + pad - y),
            input,
            rows,
            more: (first > 0, first + shown < found.len()),
        }
    }
    /// Scroll the list just enough to include the highlighted tab.
    fn show_choice(&mut self) {
        let Some(mut list) = self.list.take() else {
            return;
        };
        let found = self.listed(&list);
        let at = self.choice(&list, &found);
        list.at = found.get(at).map(|&i| self.tabs[i].id);
        let shown = self.place_list(&list, &found).rows.len().max(1);
        list.first = list.first.clamp((at + 1).saturating_sub(shown), at);
        self.list = Some(list);
    }
    /// Move the highlight by whole rows. Single steps wrap around.
    pub fn step_list(&mut self, by: isize) {
        let Some(list) = &self.list else { return };
        let found = self.listed(list);
        if found.is_empty() {
            return;
        }
        let at = self.choice(list, &found) as isize + by;
        let len = found.len() as isize;
        let at = if by.abs() == 1 {
            at.rem_euclid(len)
        } else {
            at.clamp(0, len - 1)
        };
        let id = self.tabs[found[at as usize]].id;
        self.list.as_mut().unwrap().at = Some(id);
        self.show_choice();
        self.dirty = true;
    }
    fn go_to_choice(&mut self) {
        let Some(list) = &self.list else { return };
        let found = self.listed(list);
        if let Some(&i) = found.get(self.choice(list, &found)) {
            self.list = None;
            self.activate(i);
        }
    }
    pub fn list_key(&mut self, k: &str, text: &str) {
        self.dirty = true;
        let bound = self.c.bindings.get(&input::chord(k, self.mods)).cloned();
        if let Some(a) = bound.filter(|a| a == "tab_list" || a.starts_with("select_tab.")) {
            self.list = None;
            if a != "tab_list" {
                self.act(&a);
            }
            return;
        }
        match k {
            "escape" => self.list = None,
            "enter" | "numpadenter" => self.go_to_choice(),
            "up" => self.step_list(-1),
            "down" => self.step_list(1),
            "tab" => self.step_list(if self.mods.shift_key() { -1 } else { 1 }),
            "pageup" => self.step_list(-(ROWS as isize - 1)),
            "pagedown" => self.step_list(ROWS as isize - 1),
            _ => {
                let plain = !self.mods.control_key() && !self.mods.alt_key();
                let list = self.list.as_mut().unwrap();
                let before = list.query.len();
                if k == "backspace" {
                    list.query.pop();
                } else if plain {
                    let room = 256usize.saturating_sub(before);
                    let typed = text.chars().filter(|c| !c.is_control());
                    list.query.extend(typed.take(room / 4));
                }
                if list.query.len() == before {
                    return;
                }
                // An exact number is the most likely target of a query such as "2".
                let number = list.query.trim().parse::<usize>().ok();
                list.at = number
                    .and_then(|n| self.tabs.get(n.checked_sub(1)?))
                    .map(|t| t.id)
                    .or(list.at.filter(|_| !list.query.is_empty()));
                if list.query.is_empty() {
                    list.at = Some(self.tabs[self.index].id);
                }
                self.show_choice();
            }
        }
    }
    fn list_row(&self) -> Option<usize> {
        let list = self.list.as_ref()?;
        let place = self.place_list(list, &self.listed(list));
        let hit = |(_, r): &&(usize, Rect)| r.contains(self.pointer);
        place.rows.iter().find(hit).map(|(i, _)| *i)
    }
    pub fn list_hover(&mut self) {
        if let Some(i) = self.list_row() {
            let id = Some(self.tabs[i].id);
            let list = self.list.as_mut().unwrap();
            self.dirty |= list.at != id;
            list.at = id;
        }
    }
    /// A click on a row goes to that tab, a click outside closes the list.
    pub fn list_click(&mut self, button: MouseButton) {
        self.dirty = true;
        if let Some(i) = self.list_row() {
            if button == MouseButton::Left {
                self.list = None;
                self.activate(i);
            }
            return;
        }
        let list = self.list.as_ref().unwrap();
        let place = self.place_list(list, &self.listed(list));
        if !place.outer.contains(self.pointer) {
            self.list = None;
        }
    }
    /// Top left corner of the caret, for the input method window.
    pub fn list_caret(&self) -> Option<(u32, u32)> {
        let list = self.list.as_ref()?;
        let Rect(x, y, w, h) = self.place_list(list, &self.listed(list)).input;
        let (cw, ch) = self.cell;
        let shown = cells(tail(&list.query, self.query_room(w)));
        Some((x + cw / 2 + shown * cw, y + (h - ch) / 2))
    }
    /// Cells for the query, next to the number of matches.
    fn query_room(&self, width: u32) -> u32 {
        let count = 2 * cells(&self.tabs.len().to_string()) + 3;
        (width / self.cell.0).saturating_sub(count + 3)
    }
    pub fn draw_tab_list(&self, c: &mut Canvas) {
        let Some(list) = &self.list else { return };
        let th = self.theme();
        let found = self.listed(list);
        let place = self.place_list(list, &found);
        let Rect(x, y, w, h) = place.outer;
        let (cw, ch) = self.cell;
        c.panel([x, y, w, h], self.px(7.), th.raised, th.border, th.dark);
        let Rect(ix, iy, iw, ih) = place.input;
        c.boxed([ix, iy, iw, ih], self.px(5.), th.bg, th.accent);
        let room = self.query_room(iw);
        if list.query.is_empty() {
            let hint = self
                .lang
                .tr("Go to tab by title or number", "輸入標題或編號");
            c.label(
                ix + cw / 2 + cw / 2,
                iy,
                ih,
                &ellipsize(hint, room),
                th.faint,
            )
        } else {
            c.grid(ix + cw / 2, iy, ih, tail(&list.query, room), th.fg)
        }
        if let Some((cx, cy)) = self.list_caret() {
            let inset = self.px(2.);
            c.rect(cx + 1, cy + inset, inset.max(1), ch - 2 * inset, th.accent)
        }
        let count = format!("{} / {}", found.len(), self.tabs.len());
        if cells(&count) * cw + cw < iw {
            c.grid(
                ix + iw - cells(&count) * cw - cw / 2,
                iy,
                ih,
                &count,
                th.muted,
            );
        }
        if found.is_empty() {
            let top = iy + ih + self.px(6.);
            let text = self.lang.tr("No matching tabs", "沒有符合的分頁");
            c.label(x + 2 * cw, top, self.row_height(), text, th.muted);
            return;
        }
        let digits = cells(&self.tabs.len().to_string());
        let chosen = found[self.choice(list, &found)];
        for &(i, Rect(rx, ry, rw, rh)) in &place.rows {
            let tab = &self.tabs[i];
            let current = i == chosen;
            if current {
                let inset = self.px(4.);
                let r = self.px(5.);
                c.round(rx + inset, ry + 1, rw - 2 * inset, rh - 2, r, th.selection)
            }
            let mark = rx + cw;
            if i == self.index {
                c.check(mark, ry + rh / 2 - cw / 2, cw, th.accent)
            } else {
                draw_activity(c, mark, ry + rh / 2, tab.activity, &th)
            }
            if tab.color != 0 {
                let (t, inset) = (self.px(3.).max(2), rh / 5);
                let left = mark + cw + cw / 2;
                c.round(
                    left,
                    ry + inset,
                    t,
                    rh - 2 * inset,
                    t / 2,
                    dialog::COLORS[tab.color],
                )
            }
            // Secondary text is too weak on the highlight.
            let weak = if current { th.fg } else { th.muted };
            let number = (i + 1).to_string();
            let left = mark + 2 * cw + cw / 2;
            c.grid(left + (digits - cells(&number)) * cw, ry, rh, &number, weak);
            let left = left + (digits + 1) * cw;
            let key = self
                .c
                .shortcut_label(&format!("select_tab.{}", i + 1), self.active().pass);
            let mut end = rx + rw - cw - cw / 2;
            // The title matters more than the shortcut in a small window.
            if !key.is_empty() && rw >= 40 * cw {
                end -= cells(&key) * cw;
                c.grid(end, ry, rh, &key, weak);
                end -= cw;
            }
            let title = ellipsize(tab.label(), end.saturating_sub(left) / cw);
            c.label(left, ry, rh, &title, th.fg);
        }
        let (above, below) = place.more;
        let size = cw * 2 / 3;
        if above {
            c.chevron(x + w / 2, iy + ih + self.px(3.), size, true, th.muted)
        }
        if below {
            c.chevron(x + w / 2, y + h - self.px(5.), size, false, th.muted)
        }
    }
}

#[test]
fn every_word_must_match_the_number_or_title() {
    for (query, found) in [
        ("", true),
        ("  ", true),
        ("LOGS", true),
        ("prod logs", true),
        ("logs prod", true),
        ("12", true),
        ("2 prod", true),
        ("prod mail", false),
        ("3", false),
        ("伺服", true),
    ] {
        assert_eq!(matches(query, 12, "Prod 伺服器 logs"), found, "{query}");
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use bar::Hit;

    fn many(dir: &tempfile::TempDir, count: usize) -> App {
        let mut app = App::fixture(dir.path().join("test.toml"), "exec cat");
        app.extent = PhysicalSize::new(880, 620);
        while app.tabs.len() < count {
            let command = app.active().command.clone();
            app.tabs.push(Tab::spawn(
                &app.c,
                app.size,
                app.wake.clone(),
                format!("host {}", app.tabs.len() + 1),
                command,
            ));
        }
        app
    }
    fn typed(app: &mut App, text: &str) {
        for c in text.chars() {
            app.key_event(
                &c.to_string(),
                &c.to_string(),
                &Key::Unidentified(winit::keyboard::NativeKey::Unidentified),
            );
        }
    }
    fn press(app: &mut App, k: &str) {
        app.key_event(
            k,
            "",
            &Key::Unidentified(winit::keyboard::NativeKey::Unidentified),
        );
    }
    fn chosen(app: &App) -> usize {
        let list = app.list.as_ref().unwrap();
        let found = app.listed(list);
        found[app.choice(list, &found)]
    }

    #[test]
    fn filters_and_opens_a_tab_without_sending_keys_to_the_shell() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = many(&dir, 15);
        app.act("tab_list");
        assert_eq!(chosen(&app), 0);
        typed(&mut app, "host 1");
        // "host 1" also matches 10 to 15, whose titles contain the digit.
        let list = app.list.as_ref().unwrap();
        assert_eq!(app.listed(list), [9, 10, 11, 12, 13, 14]);
        press(&mut app, "down");
        assert_eq!(chosen(&app), 10);
        press(&mut app, "enter");
        assert!(app.list.is_none());
        assert_eq!(app.index, 10);
        assert!(
            app.tabs
                .iter()
                .all(|t| t.io.as_ref().unwrap().input.stats().1 == 0)
        );
        // A bare number picks that tab even though other tabs contain the digit.
        app.act("tab_list");
        typed(&mut app, "2");
        assert_eq!(chosen(&app), 1);
        press(&mut app, "backspace");
        assert_eq!(chosen(&app), 10);
        typed(&mut app, "nothing");
        press(&mut app, "enter");
        assert!(app.list.is_some() && app.index == 10);
        press(&mut app, "escape");
        assert!(app.list.is_none() && app.index == 10);
    }

    #[test]
    fn the_choice_survives_other_tabs_closing_and_stays_visible() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = many(&dir, 30);
        app.act("tab_list");
        press(&mut app, "up");
        assert_eq!(chosen(&app), 29);
        for (key, at) in [
            ("pageup", 18),
            ("up", 17),
            ("pagedown", 28),
            ("down", 29),
            ("down", 0),
        ] {
            press(&mut app, key);
            assert_eq!(chosen(&app), at, "{key}");
            let list = app.list.as_ref().unwrap();
            let place = app.place_list(list, &app.listed(list));
            assert!(place.rows.iter().any(|(i, _)| *i == at));
            assert_eq!(
                place.more,
                (place.rows[0].0 > 0, place.rows.last().unwrap().0 < 29)
            );
        }
        press(&mut app, "up");
        let id = app.tabs[29].id;
        app.remove(&[app.tabs[3].id, app.tabs[4].id]);
        assert_eq!(app.tabs[chosen(&app)].id, id);
        app.remove(&[id]);
        assert_eq!(chosen(&app), 0);
        // Closing the tab in front ends the session the list belongs to.
        app.remove(&[app.active().id]);
        assert!(app.list.is_none());
    }

    #[test]
    fn the_overflow_number_opens_the_list_and_its_arrows_still_scroll() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = many(&dir, 20);
        for side in ["top", "left"] {
            app.c.tabs.position = side.into();
            app.pending = Some(app.extent);
            app.resize();
            if side == "left" {
                app.extent.height = 300;
            }
            app.offset = 0;
            let more = |app: &App| {
                let bar = app.bar();
                bar.slots.iter().find(|(h, _)| *h == Hit::More).unwrap().1
            };
            let Rect(x, y, w, h) = more(&app);
            for (part, hit) in [(1, Hit::More), (3, Hit::List), (5, Hit::Next)] {
                app.pointer = (x + w * part / 6, y + h / 2);
                assert_eq!(app.hit(), Some(hit));
            }
            app.click(MouseButton::Left, true);
            app.click(MouseButton::Left, false);
            assert_eq!(app.bar().first, 1);
            app.pointer.0 = x + w / 2;
            app.click(MouseButton::Left, true);
            app.click(MouseButton::Left, false);
            let list = app.list.as_ref().unwrap();
            let Rect(rx, ry, _, rh) = app.place_list(list, &app.listed(list)).rows[2].1;
            app.move_pointer((rx + 20, ry + rh / 2));
            assert_eq!(chosen(&app), 2);
            // Pressing outside only closes the list.
            app.pointer = (app.extent.width - 1, app.extent.height - 1);
            app.click(MouseButton::Left, true);
            app.click(MouseButton::Left, false);
            assert!(app.list.is_none() && app.index == 0 && app.selecting.is_none());
        }
    }

    #[test]
    fn small_windows_keep_the_list_inside_the_terminal() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = many(&dir, 25);
        app.tabs[24].name = "很長的分頁標題".repeat(20);
        for (w, h) in [(880, 620), (300, 200), (130, 90)] {
            app.pending = Some(PhysicalSize::new(w, h));
            app.resize();
            app.list = None;
            app.act("tab_list");
            typed(&mut app, "25");
            let mut frame = vec![0; (w * h * 4) as usize];
            app.paint(&mut frame, false);
            press(&mut app, "backspace");
            press(&mut app, "backspace");
            app.paint(&mut frame, false);
            let list = app.list.as_ref().unwrap();
            let place = app.place_list(list, &app.listed(list));
            assert!(!place.rows.is_empty());
            assert!(place.outer.0 + place.outer.2 <= w);
            if h > 100 {
                assert!(place.outer.1 + place.outer.3 <= h);
            }
        }
    }
}
