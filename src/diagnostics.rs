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
            let mut lines = vec![
                format!(
                    "{} {}   {} {}   {} {}",
                    l.tr("Private bytes", "私有位元組"),
                    private().unwrap_or_default(),
                    l.tr("Sessions", "工作階段"),
                    self.tabs.iter().filter(|t| t.io.is_some()).count(),
                    l.tr("Pending frame", "待重繪"),
                    u8::from(self.dirty)
                ),
                format!(
                    "{} {}/{}   {} {}   {} {}",
                    l.tr("Glyphs", "字形"),
                    f.used,
                    f.high,
                    l.tr("Evictions", "淘汰"),
                    f.evictions,
                    l.tr("GPU frame", "GPU 畫面"),
                    self.extent.width as usize * self.extent.height as usize * 4
                ),
                l.tr(
                    "ID   History   Read   Write   Links    (bytes / peak)",
                    "識別碼   回捲   讀取   寫入   連結    (位元組 / 峰值)",
                )
                .into(),
            ];
            for t in &self.tabs {
                let (r, w) =
                    t.io.as_ref()
                        .map(|io| (io.output.stats(), io.input.stats()))
                        .unwrap_or_default();
                let links = &t.screen.links;
                lines.push(format!(
                    "#{}   {}/{}   {}/{}   {}/{}   {}/{}",
                    t.id, t.budget.used, t.budget.high, r.0, r.1, w.0, w.1, links.bytes, links.high
                ))
            }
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
        c.shadow(x, y, w, h, th.dark);
        c.boxed([x, y, w, h], self.px(7.), th.raised, th.border);
        for (i, line) in self.stats.lines.iter().take(rows as usize).enumerate() {
            let color = if i == 0 { th.fg } else { th.muted };
            c.text(
                x + pad,
                y + pad + i as u32 * c.ch,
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
