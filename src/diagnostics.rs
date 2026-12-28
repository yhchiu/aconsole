use super::*;
use bar::Rect;

#[cfg(target_os = "linux")]
fn private() -> Option<usize> {
    let stat = std::fs::read_to_string("/proc/self/smaps_rollup").ok()?;
    Some(
        stat.lines()
            .filter(|l| l.starts_with("Private_Dirty:") || l.starts_with("Private_Clean:"))
            .filter_map(|l| l.split_whitespace().nth(1)?.parse::<usize>().ok())
            .sum::<usize>()
            * 1024,
    )
}
#[cfg(not(target_os = "linux"))]
fn private() -> Option<usize> {
    Some(memory_stats::memory_stats()?.virtual_mem)
}
fn mib(bytes: usize) -> String {
    format!("{:.1}", bytes as f64 / MIB as f64)
}
fn kib(bytes: usize) -> String {
    format!("{:.1}", bytes as f64 / 1024.)
}
/// Pad columns to a common width, numbers to the right.
fn align<const N: usize>(rows: &[[String; N]]) -> Vec<String> {
    let widths: [u32; N] =
        std::array::from_fn(|i| rows.iter().map(|r| cells(&r[i])).max().unwrap_or(0));
    rows.iter()
        .map(|row| {
            let mut line = String::new();
            for (i, (text, width)) in row.iter().zip(widths).enumerate() {
                let pad = " ".repeat((width - cells(text)) as usize);
                if i == 0 {
                    line += &format!("{text}{pad}")
                } else {
                    line += &format!("   {pad}{text}")
                }
            }
            line
        })
        .collect()
}
#[derive(Clone, Copy, PartialEq)]
enum Button {
    Copy,
    Close,
}

/// Use the same bounds for input until the next frame is painted.
#[derive(Default)]
pub struct Panel {
    pub outer: Rect,
    copy: Rect,
    close: Rect,
}

impl Panel {
    fn button(&self, point: (u32, u32)) -> Option<Button> {
        if self.copy.contains(point) {
            Some(Button::Copy)
        } else if self.close.contains(point) {
            Some(Button::Close)
        } else {
            None
        }
    }
}

#[derive(Default)]
pub struct Report {
    pub next: Option<Instant>,
    lines: Vec<String>,
    pub panel: Panel,
    pressed: Option<Button>,
}

impl Report {
    fn snapshot(&self) -> copy::Output {
        copy::Output {
            text: self.lines.join("\n"),
            html: None,
        }
    }
}

impl App {
    pub fn stats_press(&mut self, button: MouseButton) -> bool {
        if !self.stats.panel.outer.contains(self.pointer) {
            return false;
        }
        if button == MouseButton::Left {
            self.stats.pressed = self.stats.panel.button(self.pointer);
            self.dirty |= self.stats.pressed.is_some();
        }
        true
    }

    pub fn stats_release(&mut self) -> bool {
        let Some(button) = self.stats.pressed.take() else {
            return false;
        };
        self.dirty = true;
        if self.dialog.is_none() && self.stats.panel.button(self.pointer) == Some(button) {
            match button {
                Button::Close => self.act("diagnostics"),
                Button::Copy => {
                    let written = self.write(self.stats.snapshot()).is_ok();
                    let (msg, tone) = clipboard::copy_result(self.lang, "plain", written);
                    self.toast_as(msg, tone);
                }
            }
        }
        true
    }

    pub fn cancel_stats_press(&mut self) {
        self.dirty |= self.stats.pressed.take().is_some();
    }

    pub fn stats_hover(&mut self, previous: (u32, u32)) {
        let panel = &self.stats.panel;
        let before = self
            .frame
            .pointer_inside
            .then(|| panel.button(previous))
            .flatten();
        self.dirty |= before != panel.button(self.pointer);
    }

    pub fn over_stats(&self) -> bool {
        self.stats.pressed.is_some() || self.stats.panel.outer.contains(self.pointer)
    }

    pub fn measure(&mut self, next: &mut Option<Instant>) {
        let Some(due) = self.stats.next else { return };
        if due <= Instant::now() {
            let l = self.lang;
            let f = &self.fonts;
            let memory = private().map_or("—".into(), |n| format!("{} MiB", mib(n)));
            let mut lines = vec![
                format!(
                    "{} {memory}   {} {}   {} {}",
                    l.tr("Private memory", "私有記憶體"),
                    l.tr("Sessions", "工作階段"),
                    self.tabs.iter().filter(|t| t.io.is_some()).count(),
                    l.tr("Pending frames", "待重繪"),
                    u8::from(self.dirty)
                ),
                format!(
                    "{} {} / {} KiB   {} {}   {} {} MiB",
                    l.tr("Glyph cache", "字形快取"),
                    kib(f.used),
                    kib(f.high),
                    l.tr("Evictions", "淘汰"),
                    f.evictions,
                    l.tr("Frame buffer", "畫面緩衝"),
                    mib(self.extent.width as usize * self.extent.height as usize * 4)
                ),
                l.tr("Each tab, in use / peak", "各分頁用量，目前 / 峰值")
                    .into(),
            ];
            let mut rows = vec![
                [
                    l.tr("Tab", "分頁"),
                    l.tr("History MiB", "回捲 MiB"),
                    l.tr("Read KiB", "讀取 KiB"),
                    l.tr("Write KiB", "寫入 KiB"),
                    l.tr("Links KiB", "連結 KiB"),
                ]
                .map(String::from),
            ];
            for (i, t) in self.tabs.iter().enumerate() {
                let (r, w) =
                    t.io.as_ref()
                        .map(|io| (io.output.stats(), io.input.stats()))
                        .unwrap_or_default();
                let links = &t.screen.links;
                let pair = |unit: fn(usize) -> String, used, high| {
                    format!("{} / {}", unit(used), unit(high))
                };
                rows.push([
                    format!("[{}] #{}", i + 1, t.id),
                    pair(mib, t.budget.used, t.budget.high),
                    pair(kib, r.0, r.1),
                    pair(kib, w.0, w.1),
                    pair(kib, links.bytes, links.high),
                ])
            }
            lines.extend(align(&rows));
            self.stats.lines = lines;
            self.dirty = true;
            self.stats.next = Some(Instant::now() + Duration::from_secs(1))
        }
        if let Some(at) = self.stats.next {
            *next = Some(next.map_or(at, |n| n.min(at)))
        }
    }
    /// Resource usage in a floating panel at the top left of the terminal.
    pub fn draw_stats(&self, c: &mut Canvas) -> Panel {
        if self.stats.lines.is_empty() {
            return Panel::default();
        }
        let th = self.theme();
        let (ox, oy, _, _) = self.margins();
        let pad = self.px(8.);
        let (x, y) = (ox + c.cw, oy + c.ch);
        let room = (self.size.0 as u32 * c.cw).saturating_sub(c.cw + 2 * pad);
        let bh = c.ch + self.px(6.);
        let header = bh + pad;
        let available = (self.size.1 as u32 * c.ch).saturating_sub(c.ch + 2 * pad + header);
        let width = self
            .stats
            .lines
            .iter()
            .map(|l| draw::cells(l))
            .max()
            .unwrap_or(0)
            .min(room / c.cw);
        let rows = (self.stats.lines.len() as u32).min(available / c.ch);
        let (w, h) = (width * c.cw + 2 * pad, header + rows * c.ch + 2 * pad);
        c.panel([x, y, w, h], self.px(7.), th.raised, th.border, th.dark);
        let bw = (8 * c.cw).min((width * c.cw).saturating_sub(pad) / 2);
        let close = Rect(x + w - pad - bw, y + pad, bw, bh);
        let copy = Rect(close.0 - pad - bw, y + pad, bw, bh);
        let title = self.c.label("diagnostics", self.lang);
        if x + 2 * pad + cells(&title) * c.cw <= copy.0 {
            c.run(x + pad, y + pad + (bh - c.ch) / 2, &title, th.fg, true);
        }
        for (button, rect, label) in [
            (Button::Copy, copy, self.lang.tr("Copy", "複製")),
            (Button::Close, close, self.lang.tr("Close", "關閉")),
        ] {
            let Rect(bx, by, bw, bh) = rect;
            let hover = self.frame.pointer_inside
                && self.menu.is_none()
                && self.list.is_none()
                && self.dialog.is_none()
                && rect.contains(self.pointer);
            let fill = if hover && self.stats.pressed == Some(button) {
                th.selection
            } else if hover {
                th.hover
            } else {
                th.raised
            };
            c.boxed(
                [bx, by, bw, bh],
                self.px(5.),
                fill,
                if hover { th.accent } else { th.border },
            );
            let label = ellipsize(label, bw / c.cw);
            c.label(bx + (bw - cells(&label) * c.cw) / 2, by, bh, &label, th.fg);
        }
        for (i, line) in self.stats.lines.iter().take(rows as usize).enumerate() {
            let color = if i == 0 { th.fg } else { th.muted };
            // Fallback fonts for Chinese text may not advance by whole cells.
            c.grid(
                x + pad,
                y + pad + header + i as u32 * c.ch,
                c.ch,
                &draw::ellipsize(line, width),
                color,
            )
        }
        Panel {
            outer: Rect(x, y, w, h),
            copy,
            close,
        }
    }
}
#[test]
fn disabled() {
    assert!(Report::default().next.is_none());
    assert!(private().is_some_and(|n| n > 0))
}

#[cfg(all(test, target_os = "linux"))]
#[test]
fn closing_panel_removes_its_wakeup() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::fixture(dir.path().join("test.toml"), "exec cat");
    app.act("diagnostics");
    let mut next = None;
    app.measure(&mut next);
    assert!(next.is_some());
    assert!(!app.stats.lines.is_empty());
    app.act("diagnostics");
    app.dirty = false;
    for other in [None, Some(Instant::now() + Duration::from_secs(30))] {
        let mut next = other;
        app.measure(&mut next);
        assert_eq!(next, other);
        assert!(!app.dirty);
        assert!(app.stats.lines.is_empty());
    }
}

#[cfg(all(test, target_os = "linux"))]
#[test]
fn clipped_panel_keeps_both_buttons_and_copies_the_full_report() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::fixture(dir.path().join("test.toml"), "exec cat");
    app.tab().screen.feed(b"terminal marker");
    app.c.clipboard.default_copy_format = "html".into();
    app.act("diagnostics");
    for (dpi, lang) in [(1., Lang(false)), (2., Lang(true))] {
        app.lang = lang;
        app.scale(dpi);
        let (_, _, dx, dy) = app.margins();
        let (cw, ch) = app.cell;
        let (w, h) = (dx + 22 * cw, dy + 5 * ch);
        app.pending = Some(PhysicalSize::new(w, h));
        app.resize();
        app.stats.next = Some(Instant::now());
        app.measure(&mut None);
        let mut pixels = vec![0; (4 * w * h) as usize];
        app.paint(&mut pixels, true);
        let Panel { outer, copy, close } = &app.stats.panel;
        assert!(outer.0 + outer.2 <= w && outer.1 + outer.3 <= h);
        assert!(copy.0 + copy.2 < close.0);
        for &Rect(x, y, bw, bh) in [copy, close] {
            assert!(bw >= 5 * cw && bh >= ch);
            assert!(outer.contains((x, y)) && outer.contains((x + bw - 1, y + bh - 1)));
        }
        let out = app.stats.snapshot();
        assert!(out.html.is_none());
        assert!(
            out.text
                .starts_with(lang.tr("Private memory", "私有記憶體"))
        );
        assert!(out.text.contains(lang.tr("Links KiB", "連結 KiB")));
        assert!(out.text.contains("\n[1] #"));
        assert!(!out.text.contains("terminal marker"));
        assert_eq!(out.text.split('\n').collect::<Vec<_>>(), app.stats.lines);
    }
}

#[cfg(all(test, target_os = "linux"))]
#[test]
fn panel_clicks_stay_local_and_require_matching_release() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::fixture(dir.path().join("test.toml"), "exec cat");
    app.extent = PhysicalSize::new(820, 572);
    app.tab()
        .screen
        .feed(b"keep selection\x1b[?1002h\x1b[?1006h");
    selection::all(&mut app.tab().screen);
    let selected = selection::range(&app.active().screen).unwrap();
    app.act("diagnostics");
    app.measure(&mut None);
    let mut pixels = vec![0; (4 * app.extent.width * app.extent.height) as usize];
    app.paint(&mut pixels, true);
    let center = |Rect(x, y, w, h): Rect| (x + w / 2, y + h / 2);
    let copy = center(app.stats.panel.copy);
    let close = center(app.stats.panel.close);
    let body = center(app.stats.panel.outer);
    app.dirty = false;
    app.move_pointer(copy);
    assert!(app.dirty);
    app.dirty = false;
    app.move_pointer((copy.0 + 1, copy.1));
    assert!(!app.dirty);
    for (from, to) in [(copy, close), (close, body), (body, close)] {
        app.move_pointer(from);
        app.click(MouseButton::Left, true);
        assert!(app.report.is_none() && app.selecting.is_none());
        app.move_pointer(to);
        app.click(MouseButton::Left, false);
        assert!(app.stats.next.is_some() && app.notice.is_empty());
    }
    app.click(MouseButton::Left, true);
    app.focus_changed(false);
    app.focus_changed(true);
    app.click(MouseButton::Left, false);
    assert!(app.stats.next.is_some());
    app.click(MouseButton::Left, true);
    app.move_pointer(body);
    app.move_pointer(close);
    app.click(MouseButton::Left, false);
    assert!(app.stats.next.is_none() && app.stats.lines.is_empty());
    assert_eq!(selection::range(&app.active().screen), Some(selected));
    assert_eq!(app.tabs.len(), 1);
}

#[test]
fn columns_line_up_in_cells_with_chinese_headings() {
    let rows = [
        ["分頁", "回捲 MiB"].map(String::from),
        ["[1] #7", "0.0 / 12.5"].map(String::from),
        ["[10] #12", "31.9 / 32.0"].map(String::from),
    ];
    let lines = align(&rows);
    let width = cells(&lines[0]);
    assert!(lines.iter().all(|l| cells(l) == width), "{lines:?}");
    assert_eq!(lines[1], "[1] #7      0.0 / 12.5");
    assert_eq!((mib(3 * MIB / 2), kib(100)), ("1.5".into(), "0.1".into()));
}
