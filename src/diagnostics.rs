use super::*;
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
#[derive(Default)]
pub struct Report {
    pub next: Option<Instant>,
    lines: Vec<String>,
}
impl App {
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
    pub fn draw_stats(&self, c: &mut Canvas) -> bar::Rect {
        if self.stats.lines.is_empty() {
            return bar::Rect::default();
        }
        let th = self.theme();
        let (ox, oy, _, _) = self.margins();
        let pad = self.px(8.);
        let room = (self.size.0 as u32).saturating_sub(2);
        let width = self
            .stats
            .lines
            .iter()
            .map(|l| draw::cells(l))
            .max()
            .unwrap_or(0)
            .min(room);
        let rows = (self.stats.lines.len() as u32).min(self.size.1 as u32);
        let (x, y) = (ox + c.cw, oy + c.ch);
        let (w, h) = (width * c.cw + 2 * pad, rows * c.ch + 2 * pad);
        c.panel([x, y, w, h], self.px(7.), th.raised, th.border, th.dark);
        for (i, line) in self.stats.lines.iter().take(rows as usize).enumerate() {
            let color = if i == 0 { th.fg } else { th.muted };
            // Fallback fonts for Chinese text may not advance by whole cells.
            c.grid(
                x + pad,
                y + pad + i as u32 * c.ch,
                c.ch,
                &draw::ellipsize(line, width),
                color,
            )
        }
        bar::Rect(x, y, w, h)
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
