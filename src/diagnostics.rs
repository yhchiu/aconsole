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
    pub fn draw_stats(&self, c: &mut Canvas) {
        for (i, line) in self.stats.lines.iter().enumerate() {
            let y = (i as u32 + 2) * c.ch;
            if y >= c.height {
                break;
            }
            c.rect(0, y, c.width, c.ch, menu::PANEL);
            c.text(c.cw, y, line, FG)
        }
    }
}
#[test]
fn disabled() {
    assert!(Report::default().next.is_none());
    assert!(private().is_some_and(|n| n > 0))
}
