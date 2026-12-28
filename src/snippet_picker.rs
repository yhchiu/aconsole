//! Terminal overlay. A single in-flight read per window coalesces navigation
//! and only the picker requesting a result may act on it.
use super::*;
use aconsole::snippets::{Entry, Library, sequence::Sequence};
use bar::Rect;
use paste::snippet::targets::Targets;
use std::sync::mpsc::{self, TryRecvError};

pub struct Index {
    lib: Library,
    search: Vec<String>,
}
pub struct Ready {
    raw: String,
    seq: Sequence,
    confirm: bool,
}
pub enum Loaded {
    Index(Arc<Index>),
    Preview(usize, String),
    Content(Ready),
}
type LoadedResult = Result<Loaded, String>;
pub struct Read {
    picker: u64,
    rx: mpsc::Receiver<LoadedResult>,
}
#[derive(Default)]
pub struct Picker {
    id: u64,
    index: Option<Arc<Index>>,
    query: String,
    matches: Vec<usize>,
    at: usize,
    preview: Option<(usize, String)>,
    targets: Option<Targets>,
    ready: Option<Ready>,
    yes: bool,
    pages: Vec<usize>,
}
pub enum Event<'a> {
    Open,
    Key(&'a str, &'a str),
    Step(isize),
    Click(MouseButton),
    Hover,
    Loaded(LoadedResult),
}
enum Outcome {
    Stay,
    Cancel,
    Manage,
    Send,
    Error(String),
}

impl App {
    pub fn snippet_picker(&self) -> Option<&Picker> {
        self.list.as_ref()?.picker.as_deref()
    }
    pub fn receive_snippets(&mut self) {
        let Some(read) = &self.snippet_read else {
            return;
        };
        let result = match read.rx.try_recv() {
            Ok(v) => v,
            Err(TryRecvError::Empty) => return,
            Err(_) => Err(self.lang.tr("Cannot load snippets", "無法載入片段").into()),
        };
        let id = read.picker;
        self.snippet_read = None;
        if let Some(p) = self.snippet_picker() {
            if p.id == id {
                self.snippet_event(Event::Loaded(result))
            } else {
                self.snippet_event(Event::Open)
            }
        }
    }
    pub fn snippet_event(&mut self, event: Event<'_>) {
        let Some(mut p) = self.list.as_mut().and_then(|l| l.picker.take()) else {
            return;
        };
        let before = p.at;
        let hover = matches!(event, Event::Hover);
        let outcome = p.handle(self, event);
        self.dirty |= !hover || before != p.at;
        if matches!(outcome, Outcome::Stay) {
            if self.snippet_read.is_none() {
                p.schedule(self);
            }
            self.list.as_mut().unwrap().picker = Some(p);
            return;
        }
        // A held confirmation or dismissal key must not repeat into the PTY.
        self.held.clear();
        self.list = None;
        let error = match outcome {
            Outcome::Manage => return self.open_settings(settings::Target::Snippets),
            Outcome::Send => {
                let special = p.current().unwrap().special;
                let ready = p.ready.take().unwrap();
                self.send_snippet(p.targets.as_ref().unwrap(), ready.seq, special)
                    .err()
                    .map(str::to_owned)
            }
            Outcome::Error(err) => Some(err),
            _ => None,
        };
        if let Some(err) = error {
            self.toast_as(&err, Tone::Error)
        }
    }
}

impl Picker {
    fn job(&self, app: &mut App, load: impl FnOnce() -> LoadedResult + Send + 'static) {
        let (tx, rx) = mpsc::channel();
        let wake = app.wake.clone();
        app.snippet_read = Some(Read {
            picker: self.id,
            rx,
        });
        std::thread::spawn(move || {
            let _ = tx.send(load());
            wake();
        });
    }
    fn schedule(&mut self, app: &mut App) {
        let l = app.lang;
        let Some(index) = self.index.clone() else {
            let path = app.path.clone();
            self.job(app, move || {
                let lib = Library::open(&path).map_err(|e| e.message(l).to_owned())?;
                let search = lib
                    .items()
                    .iter()
                    .map(|e| e.label().to_lowercase())
                    .collect();
                Ok(Loaded::Index(Arc::new(Index { lib, search })))
            });
            return;
        };
        let Some(&i) = self.matches.get(self.at) else {
            return;
        };
        if self.ready.is_some() {
            return;
        }
        if self.targets.is_some() {
            let rules = app.c.clipboard.clone();
            self.job(app, move || {
                let entry = &index.lib.items()[i];
                let raw = index.lib.body(i).map_err(|e| e.message(l).to_owned())?;
                let seq = Sequence::parse(raw.clone(), entry.special).map_err(|e| e.message(l))?;
                let confirm = paste::validate(&raw, &rules, l)? || entry.confirm;
                Ok(Loaded::Content(Ready { raw, seq, confirm }))
            });
        } else if self.preview.as_ref().is_none_or(|(pos, _)| *pos != i) {
            self.job(app, move || {
                let text = index
                    .lib
                    .preview(i)
                    .unwrap_or_else(|e| e.message(l).to_owned());
                Ok(Loaded::Preview(i, text))
            })
        }
    }
    fn filter(&mut self) {
        self.at = 0;
        let Some(index) = &self.index else { return };
        let query = self.query.to_lowercase();
        let terms = query.split_whitespace().collect::<Vec<_>>();
        self.matches.clear();
        self.matches.extend(
            index
                .search
                .iter()
                .enumerate()
                .filter_map(|(i, label)| terms.iter().all(|t| label.contains(*t)).then_some(i)),
        );
    }
    fn current(&self) -> Option<&Entry> {
        let index = self.index.as_ref()?;
        index.lib.items().get(*self.matches.get(self.at)?)
    }
    fn step(&mut self, app: &App, by: isize) {
        if let Some(ready) = &self.ready {
            if by < 0 {
                self.pages.pop();
            } else {
                let (_, end) = self.lines(app);
                if end < ready.raw.len() {
                    self.pages.push(end)
                }
            }
        } else if self.targets.is_none() && !self.matches.is_empty() {
            self.at = (self.at as isize + by).rem_euclid(self.matches.len() as isize) as usize;
        }
    }
    fn choose(&mut self, app: &App) -> Outcome {
        if self.current().is_none() || self.targets.is_some() {
            return Outcome::Stay;
        }
        self.targets = app.snippet_targets();
        if self.targets.is_none() {
            return Outcome::Error(
                app.lang
                    .tr("Source tab unavailable or busy", "來源分頁無法接收或忙碌中")
                    .into(),
            );
        }
        Outcome::Stay
    }
    fn handle(&mut self, app: &App, event: Event<'_>) -> Outcome {
        match event {
            Event::Open => self.id = next_id(),
            Event::Loaded(Err(e)) => return Outcome::Error(e),
            Event::Loaded(Ok(Loaded::Index(index))) => {
                self.index = Some(index);
                self.filter()
            }
            Event::Loaded(Ok(Loaded::Preview(i, text))) => self.preview = Some((i, text)),
            Event::Loaded(Ok(Loaded::Content(ready))) => {
                if app.snippet_targets() != self.targets {
                    return Outcome::Error(
                        app.lang
                            .tr(
                                "Snippet targets changed. Select again.",
                                "接收分頁已改變，請重新選取。",
                            )
                            .into(),
                    );
                }
                let confirm = ready.confirm || !self.targets.as_ref().unwrap().skipped.is_empty();
                self.ready = Some(ready);
                if !confirm {
                    return Outcome::Send;
                }
            }
            Event::Hover | Event::Click(_) => {
                let layout = self.layout(app);
                let click = matches!(event, Event::Click(_));
                if !layout.outer.contains(app.pointer) {
                    if click {
                        return Outcome::Cancel;
                    }
                    return Outcome::Stay;
                }
                let left = matches!(event, Event::Click(MouseButton::Left));
                if self.ready.is_some() {
                    if left && layout.second.contains(app.pointer) {
                        return Outcome::Send;
                    }
                    if left && layout.first.contains(app.pointer) {
                        return Outcome::Cancel;
                    }
                } else if self.targets.is_none() {
                    if left && layout.first.contains(app.pointer) {
                        return self.choose(app);
                    }
                    if left && layout.second.contains(app.pointer) {
                        return Outcome::Manage;
                    }
                    for i in 0..layout.rows {
                        if layout.row(i).contains(app.pointer)
                            && layout.start + i < self.matches.len()
                        {
                            self.at = layout.start + i;
                            if left {
                                return self.choose(app);
                            }
                            break;
                        }
                    }
                }
            }
            Event::Step(by) => self.step(app, by),
            Event::Key("escape", _) => return Outcome::Cancel,
            Event::Key(k, _) if self.ready.is_some() => match k {
                "left" => self.yes = false,
                "right" => self.yes = true,
                "tab" => self.yes = !self.yes,
                "up" | "pageup" => self.step(app, -1),
                "down" | "pagedown" => self.step(app, 1),
                "enter" | "numpadenter" => {
                    return if self.yes {
                        Outcome::Send
                    } else {
                        Outcome::Cancel
                    };
                }
                _ => (),
            },
            Event::Key(_, _) if self.targets.is_some() => (),
            Event::Key(k, text) => match k {
                "enter" | "numpadenter" => return self.choose(app),
                "up" => self.step(app, -1),
                "down" => self.step(app, 1),
                "pageup" => self.step(app, -(self.layout(app).rows as isize)),
                "pagedown" => self.step(app, self.layout(app).rows as isize),
                "f2" => return Outcome::Manage,
                _ => {
                    if k == "backspace" {
                        self.query.pop();
                    } else if !app.mods.control_key() && !app.mods.alt_key() {
                        self.query.extend(
                            text.chars()
                                .filter(|c| !c.is_control())
                                .take(128usize.saturating_sub(self.query.chars().count())),
                        );
                    }
                    self.filter();
                }
            },
        }
        Outcome::Stay
    }
}

struct Layout {
    outer: Rect,
    title: Rect,
    query: Rect,
    rows: usize,
    start: usize,
    foot: Rect,
    first: Rect,
    second: Rect,
}
impl Layout {
    fn row(&self, i: usize) -> Rect {
        let Rect(x, y, w, h) = self.query;
        Rect(x, y + h * (i as u32 + 1), w, h)
    }
}

impl Picker {
    fn layout(&self, app: &App) -> Layout {
        let (cw, _) = app.cell;
        let (ox, oy, _, _) = app.margins();
        let width = app.size.0 as u32 * cw;
        let height = app.size.1 as u32 * app.cell.1;
        let w = width.min(72 * cw);
        let pad = app.px(8.).min(w / 8);
        let rh = app
            .row_height()
            .min((height.saturating_sub(2 * pad) / 5).max(1));
        // Keep buttons fixed while filtering and confirming. A second click
        // on Select should land on Cancel, never Send.
        let max_rows = self
            .index
            .as_ref()
            .map_or(3, |i| i.search.len().clamp(3, 10));
        let rows = (height.saturating_sub(2 * pad) / rh)
            .saturating_sub(4)
            .clamp(1, max_rows as u32) as usize;
        let start = (self.at + 1).saturating_sub(rows);
        let h = (rows as u32 + 4) * rh + 2 * pad;
        let x = ox + (width - w) / 2;
        let y = oy + app.px(8.).min(height.saturating_sub(h));
        let left = x + pad;
        let rw = w - 2 * pad;
        let bottom = y + h - pad - rh;
        let bw = rw.saturating_sub(pad) / 2;
        Layout {
            outer: Rect(x, y, w, h),
            title: Rect(left, y + pad, rw, rh),
            query: Rect(left, y + pad + rh, rw, rh),
            rows,
            start,
            foot: Rect(left, bottom - rh, rw, rh),
            first: Rect(left, bottom, bw, rh),
            second: Rect(left + rw - bw, bottom, bw, rh),
        }
    }
    pub fn caret(&self, app: &App) -> Option<(u32, u32)> {
        if self.targets.is_some() {
            return None;
        }
        let Rect(x, y, w, h) = self.layout(app).query;
        let (cw, ch) = app.cell;
        let count = cells(tail(&self.query, (w / cw).saturating_sub(3)));
        Some((x + cw + count * cw, y + h.saturating_sub(ch) / 2))
    }
    fn lines(&self, app: &App) -> (Vec<String>, usize) {
        let raw = &self.ready.as_ref().unwrap().raw;
        let layout = self.layout(app);
        let cols = (layout.query.2 / app.cell.0).saturating_sub(2).max(2);
        let mut lines = vec![];
        let mut pos = self.pages.last().copied().unwrap_or(0);
        for _ in 0..layout.rows {
            if pos == raw.len() {
                break;
            }
            let mut line = String::new();
            let mut used = 0;
            for ch in raw[pos..].chars() {
                let show = match ch {
                    '\t' => '→',
                    '\n' => '↵',
                    '\r' => '␍',
                    other => other,
                };
                let width = unicode_width::UnicodeWidthChar::width(show).unwrap_or(1) as u32;
                if used + width > cols || line.len() >= 1024 {
                    break;
                }
                line.push(show);
                used += width;
                pos += ch.len_utf8();
                if ch == '\n' {
                    break;
                }
            }
            lines.push(line);
        }
        (lines, pos)
    }

    pub fn draw(&self, app: &App, c: &mut Canvas) {
        let l = app.lang;
        let th = app.theme();
        let layout = self.layout(app);
        let Rect(x, y, w, h) = layout.outer;
        let cw = app.cell.0;
        let r = app.px(5.);
        c.panel([x, y, w, h], r, th.raised, th.border, th.dark);
        let label = |c: &mut Canvas, Rect(x, y, w, h): Rect, text: &str, color| {
            c.label(
                x + cw,
                y,
                h,
                &ellipsize(text, (w / cw).saturating_sub(2)),
                color,
            )
        };
        let button = |c: &mut Canvas, Rect(x, y, w, h): Rect, text: &str, selected: bool| {
            c.boxed(
                [x, y, w, h],
                r,
                if selected { th.selection } else { th.bg },
                if selected { th.accent } else { th.border },
            );
            let s = ellipsize(text, (w / cw).saturating_sub(1));
            c.label(x + w.saturating_sub(cells(&s) * cw) / 2, y, h, &s, th.fg);
        };
        if let Some(ready) = &self.ready {
            let t = self.targets.as_ref().unwrap();
            let entry = self.current().unwrap();
            let mode = if entry.special {
                l.tr("Special keys", "特殊鍵")
            } else {
                l.tr("Plain text", "純文字")
            };
            let title = format!(
                "{} · {} · {}",
                l.tr("Send snippet?", "傳送片段？"),
                mode,
                entry.label()
            );
            label(c, layout.title, &title, th.fg);
            let count = format!(
                "{} {}   ·   {} {}   ·   {} B",
                l.tr("Receiving tabs", "接收分頁"),
                t.ready.len(),
                l.tr("Keys", "按鍵"),
                ready.seq.keys.len(),
                ready.raw.len()
            );
            label(c, layout.query, &count, th.accent);
            let (lines, end) = self.lines(app);
            for (i, text) in lines.iter().enumerate() {
                let Rect(x, y, w, h) = layout.row(i);
                c.rect(x, y, w, h, th.bg);
                c.grid(x + cw, y, h, text, th.fg);
            }
            let foot = if !t.skipped.is_empty() {
                let skipped = app
                    .tabs
                    .iter()
                    .enumerate()
                    .filter(|(_, t1)| t.skipped.contains(&t1.id))
                    .map(|(i, _)| (i + 1).to_string())
                    .collect::<Vec<_>>()
                    .join(", ");
                format!("{} · {skipped}", l.tr("Busy tabs skipped", "略過忙碌分頁"))
            } else if !self.pages.is_empty() || end < ready.raw.len() {
                format!(
                    "{}   {end} / {} B",
                    l.tr("PgUp / PgDn to review", "PgUp / PgDn 檢視全文"),
                    ready.raw.len()
                )
            } else {
                l.tr(
                    "Keys and line breaks can run commands.",
                    "按鍵與換行可能執行命令。",
                )
                .to_owned()
            };
            label(c, layout.foot, &foot, th.warn);
            button(c, layout.first, l.tr("Cancel", "取消"), !self.yes);
            button(c, layout.second, l.tr("Send", "傳送"), self.yes);
            return;
        }
        let title = format!(
            "{}   ·   {} / {}",
            l.tr("Code Snippets", "程式碼片段"),
            self.matches.len(),
            self.index.as_ref().map_or(0, |i| i.search.len())
        );
        label(c, layout.title, &title, th.fg);
        let Rect(x, y, w, h) = layout.query;
        c.boxed([x, y, w, h], r, th.bg, th.accent);
        if self.query.is_empty() {
            label(
                c,
                layout.query,
                l.tr(" Filter by name or category", " 輸入名稱或分類篩選"),
                th.faint,
            );
        } else {
            c.grid(
                x + cw,
                y,
                h,
                tail(&self.query, (w / cw).saturating_sub(3)),
                th.fg,
            );
        }
        if let Some((x, y)) = self.caret(app) {
            c.rect(x, y, app.px(2.), app.cell.1, th.accent)
        }
        if let Some(index) = &self.index {
            for (row, &i) in self
                .matches
                .iter()
                .skip(layout.start)
                .take(layout.rows)
                .enumerate()
            {
                let entry = &index.lib.items()[i];
                let Rect(x, y, w, h) = layout.row(row);
                if layout.start + row == self.at {
                    c.round(x, y, w, h, r, th.selection)
                }
                let badge = (cw * 15).min(w / 3);
                label(c, Rect(x, y, w - badge, h), &entry.label(), th.fg);
                let mode = if entry.special {
                    l.tr("Special keys", "特殊鍵")
                } else {
                    l.tr("Plain text", "純文字")
                };
                label(
                    c,
                    Rect(x + w - badge, y, badge, h),
                    mode,
                    if entry.special { th.accent } else { th.muted },
                );
            }
            if self.matches.is_empty() {
                let msg = if index.search.is_empty() {
                    l.tr(
                        "No snippets yet. Choose Manage to create one.",
                        "尚無片段，請按「管理」新增。",
                    )
                } else {
                    l.tr("No matching snippets", "沒有符合的片段")
                };
                label(c, layout.row(0), msg, th.muted);
            }
        } else {
            label(c, layout.row(0), l.tr("Loading…", "載入中…"), th.muted)
        }
        if self.targets.is_some() {
            label(
                c,
                layout.foot,
                l.tr("Checking snippet…", "檢查片段中…"),
                th.muted,
            );
        } else if let Some((i, text)) = &self.preview
            && Some(i) == self.matches.get(self.at)
        {
            label(c, layout.foot, text, th.muted);
        }
        button(c, layout.second, l.tr("Manage   F2", "管理   F2"), false);
        button(
            c,
            layout.first,
            l.tr("Select   Enter", "選用   Enter"),
            self.current().is_some(),
        );
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    fn app(dir: &tempfile::TempDir) -> App {
        let mut app = App::fixture(
            dir.path().join("config.toml"),
            "stty raw -echo; printf '\\033]2;ready\\007'; exec cat > received",
        );
        app.pump_until(|a| a.active().title == "ready");
        app
    }
    fn finish_loading(app: &mut App) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while app.snippet_read.is_some() {
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(2));
            app.receive_snippets();
        }
    }
    fn fixture(dir: &tempfile::TempDir) -> App {
        let app = app(dir);
        let mut lib = Library::open(&app.path).unwrap();
        let mut entry = Entry {
            name: "Status".into(),
            category: "Git".into(),
            ..Default::default()
        };
        lib.save(None, entry.clone(), "literal{Enter}").unwrap();
        entry.special = true;
        entry.confirm = true;
        entry.category = "Tools".into();
        lib.save(None, entry.clone(), "{Ctrl+C}clear{Enter}")
            .unwrap();
        lib.save(None, entry.clone(), "valid{Enter}{Typo}").unwrap();
        entry.confirm = false;
        lib.save(None, entry, "line one\nline two").unwrap();
        app
    }
    fn verify(dir: &tempfile::TempDir, expected: &[u8]) {
        let file = dir.path().join("received");
        let deadline = Instant::now() + Duration::from_secs(4);
        loop {
            let got = std::fs::read(&file).unwrap_or_default();
            if got.len() >= expected.len() || Instant::now() >= deadline {
                assert_eq!(got, expected);
                return;
            }
            std::thread::sleep(Duration::from_millis(5))
        }
    }
    #[test]
    fn cancellation_invalid_tail_and_replaced_recipient_never_send_a_prefix() {
        let a = tempfile::tempdir().unwrap();
        let b = tempfile::tempdir().unwrap();
        let mut t = fixture(&a);
        t.tabs.push(app(&b).tabs.pop().unwrap());
        t.act("sync_all");
        t.act("snippets");
        t.key("escape", "");
        t.act("snippets");
        finish_loading(&mut t);
        t.key("down", "");
        t.key("enter", "");
        finish_loading(&mut t);
        let p = t.snippet_picker().unwrap();
        assert!(!p.yes && p.ready.is_some());
        assert_eq!(p.targets.as_ref().unwrap().ready.len(), 2);
        t.tabs[1].id = next_id();
        t.key("right", "");
        t.key("enter", "");
        assert!(t.notice.contains("changed"));
        t.act("snippets");
        finish_loading(&mut t);
        t.key("down", "");
        t.key("down", "");
        t.key("enter", "");
        finish_loading(&mut t);
        assert!(t.list.is_none() && t.notice.contains("unknown key"));
        t.act("snippets");
        finish_loading(&mut t);
        t.key("up", "");
        t.key("enter", "");
        finish_loading(&mut t);
        assert!(t.snippet_picker().unwrap().ready.is_some());
        let enter = winit::keyboard::PhysicalKey::Code(winit::keyboard::KeyCode::Enter);
        assert!(t.accept_key(enter, true, false));
        t.key("enter", ""); // Default cancel, even with multiline confirmation.
        assert!(!t.accept_key(enter, true, true));
        assert!(t.accept_key(enter, false, false));
        t.act("snippets");
        finish_loading(&mut t);
        t.key("enter", "");
        t.focus_changed(false);
        t.focus_changed(true);
        finish_loading(&mut t);
        t.key("z", "z");
        verify(&a, b"z");
        verify(&b, b"z");
    }
    #[test]
    fn choose_by_category_and_confirm_frozen_text_without_reopening_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let mut t = fixture(&dir);
        t.c = Config::parse("[keys]\nsnippets='F7'\nsave_snippet='F8'").unwrap();
        t.key("f7", "");
        t.key("t", "TOOLs Sta");
        finish_loading(&mut t);
        assert_eq!(t.snippet_picker().unwrap().matches.len(), 3);
        t.key("enter", "");
        finish_loading(&mut t);
        let mut db = Library::open(&t.path).unwrap();
        db.delete(1).unwrap();
        t.key("right", "");
        t.key("right", "");
        t.key("enter", "");
        t.key("f7", "");
        finish_loading(&mut t);
        t.key("enter", "");
        finish_loading(&mut t);
        t.key("!", "!");
        verify(&dir, b"\x03clear\rliteral{Enter}!");
    }
    #[test]
    fn mouse_selection_and_scrollable_unicode_preview() {
        let dir = tempfile::tempdir().unwrap();
        let mut t = fixture(&dir);
        let mut lib = Library::open(&t.path).unwrap();
        let raw = "甲乙丙丁\n".repeat(50);
        lib.save(
            Some(0),
            Entry {
                name: "long".into(),
                ..Default::default()
            },
            &raw,
        )
        .unwrap();
        t.act("snippets");
        finish_loading(&mut t);
        let Rect(x, y, _, _) = t.snippet_picker().unwrap().layout(&t).row(0);
        t.pointer = (x + 4, y + 4);
        t.list_click(MouseButton::Left);
        finish_loading(&mut t);
        let p = t.snippet_picker().unwrap();
        let end = p.lines(&t).1;
        assert!(end > 0 && end < raw.len() && raw.is_char_boundary(end));
        t.step_list(1);
        assert_eq!(t.snippet_picker().unwrap().pages, [end]);
        t.step_list(-1);
        assert!(t.snippet_picker().unwrap().pages.is_empty());
        t.pointer = (0, 0);
        t.list_click(MouseButton::Left);
        assert!(t.list.is_none());
        t.act("snippets");
        finish_loading(&mut t);
        let Rect(x, y, _, _) = t.snippet_picker().unwrap().layout(&t).first;
        t.pointer = (x + 4, y + 4);
        t.list_click(MouseButton::Left);
        finish_loading(&mut t);
        assert!(t.snippet_picker().unwrap().ready.is_some());
        t.list_click(MouseButton::Left);
        assert!(t.list.is_none());
        t.key("x", "x");
        verify(&dir, b"x");
    }
}
