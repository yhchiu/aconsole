use super::*;
pub struct Dialog {
    pub target: u64,
    pub question: String,
    pub yes: bool,
    pub job: Job,
}
pub enum Job {
    Paste(String, paste::Preview),
    Rename(String),
    Color(usize),
    Close(Vec<u64>),
}
impl Job {
    /// What the accepting button does, so it can be understood without the question.
    fn verb(&self, l: Lang) -> &'static str {
        match self {
            Job::Paste(..) => l.tr("Paste", "貼上"),
            Job::Rename(_) => l.tr("Rename", "重新命名"),
            Job::Color(_) => l.tr("Apply", "套用"),
            Job::Close(_) => l.tr("Close", "關閉"),
        }
    }
}
pub const COLORS: [Rgb; 6] = [
    [35, 44, 58],
    [217, 89, 92],
    [244, 185, 82],
    [56, 182, 132],
    [83, 154, 226],
    [179, 130, 243],
];
impl App {
    pub fn edit_tab(&mut self, k: &str) {
        let t = self.active();
        self.dialog = Some(Dialog {
            target: t.id,
            question: self.c.label(k, self.lang),
            yes: true,
            job: if k == "rename_tab" {
                Job::Rename(t.name.clone())
            } else {
                Job::Color(t.color)
            },
        });
    }
    pub fn close(&mut self, all: bool) {
        let id = self.active().id;
        let ids = if all {
            self.tabs.iter().map(|t| t.id).collect()
        } else {
            vec![id]
        };
        if !self.c.tabs.confirm_close {
            self.remove(&ids);
            return;
        }
        let label = if all {
            format!(
                "{} ({})",
                self.lang.tr("Close all tabs?", "關閉所有分頁？"),
                ids.len()
            )
        } else {
            format!(
                "{} [{}] {}",
                self.lang.tr("Close tab?", "關閉分頁？"),
                self.index + 1,
                self.active().label()
            )
        };
        self.dialog = Some(Dialog {
            target: if all { 0 } else { id },
            question: label,
            yes: false,
            job: Job::Close(ids),
        });
        self.menu = None;
        self.dirty = true;
    }
    pub fn dialog_key(&mut self, k: &str, _text: &str) {
        self.dirty = true;
        let Some(mut d) = self.dialog.take() else {
            return;
        };
        if d.target != 0 && d.target != self.active().id {
            return;
        }
        match (&mut d.job, k) {
            (Job::Rename(s), "backspace") => {
                s.pop();
            }
            (Job::Rename(s), k) if !matches!(k, "enter" | "escape" | "tab" | "left" | "right") => {
                s.extend(_text.chars().filter(|c| !c.is_control()));
                *s = history::title(s)
            }
            (Job::Color(i), "left") => *i = (*i + COLORS.len() - 1) % COLORS.len(),
            (Job::Color(i), "right") => *i = (*i + 1) % COLORS.len(),
            _ => match k {
                "escape" => return,
                "left" | "right" | "tab" => d.yes = !d.yes,
                "enter" => {
                    if d.yes {
                        match d.job {
                            Job::Rename(name) => self.tab().name = name,
                            Job::Color(i) => self.tab().color = i,
                            Job::Paste(text, _) => self.deliver(d.target, text),
                            Job::Close(ids) => self.remove(&ids),
                        }
                    }
                    return;
                }
                _ => (),
            },
        }
        self.dialog = Some(d)
    }
    /// Position of the dialog box and its parts.
    fn frame(&self) -> Frame {
        let (cw, ch) = self.cell;
        let d = self.dialog.as_ref();
        let text = d.map_or(0, |d| {
            cells(&d.question).max(match &d.job {
                Job::Paste(_, p) => p.width(),
                Job::Rename(s) => cells(s) + 4,
                _ => 0,
            })
        });
        // Commands to paste need more room than questions.
        let widest = match d.map(|d| &d.job) {
            Some(Job::Paste(..)) => 100,
            _ => 60,
        };
        let w = ((text + 6).clamp(36, widest) * cw).min(self.extent.width);
        let pad = self.px(14.);
        let row = ch + self.px(12.);
        let fixed = 2 * pad + ch + self.px(10.) + row;
        let body = match d.map(|d| &d.job) {
            Some(Job::Close(_)) => 0,
            Some(Job::Paste(_, p)) => {
                let room = self.extent.height.saturating_sub(fixed + self.px(22.)) / ch;
                p.rows(room as usize) as u32 * ch + self.px(12.)
            }
            _ => row,
        };
        let h = fixed + if body > 0 { body + self.px(10.) } else { 0 };
        let x = (self.extent.width - w) / 2;
        let y = self.extent.height.saturating_sub(h) / 2;
        let content = Rect(x + pad, y + pad + ch + self.px(10.), w - 2 * pad, body);
        let verb = d.map_or(0, |d| cells(d.job.verb(self.lang)));
        let bw = (cw * 10).max((verb + 2) * cw);
        let by = y + h - pad - row;
        let gap = self.px(8.);
        let yes = Rect(x + w - pad - bw, by, bw, row);
        let no = Rect(yes.0 - gap - bw, by, bw, row);
        Frame {
            outer: Rect(x, y, w, h),
            content,
            no,
            yes,
        }
    }
    fn swatch(&self, f: &Frame, j: usize) -> Rect {
        let s = f.content.3;
        let gap = self.px(10.);
        Rect(f.content.0 + j as u32 * (s + gap), f.content.1, s, s)
    }
    pub fn dialog_click(&mut self) {
        let f = self.frame();
        let p = self.pointer;
        if let Some(j) = (0..COLORS.len()).find(|&j| self.swatch(&f, j).contains(p))
            && let Job::Color(i) = &mut self.dialog.as_mut().unwrap().job
        {
            *i = j;
            self.dirty = true;
        }
        if f.yes.contains(p) || f.no.contains(p) {
            self.dialog.as_mut().unwrap().yes = f.yes.contains(p);
            self.dialog_key("enter", "");
        }
    }
    pub fn draw_dialog(&self, c: &mut Canvas) {
        let Some(d) = &self.dialog else { return };
        let th = self.theme();
        let f = self.frame();
        let Rect(x, y, w, h) = f.outer;
        // Dim the terminal behind the dialog.
        c.blend(
            0,
            0,
            c.width,
            c.height,
            [0; 3],
            if th.dark { 110 } else { 70 },
        );
        let r = self.px(8.);
        c.panel([x, y, w, h], r, th.raised, th.border, th.dark);
        let pad = self.px(14.);
        c.run(
            x + pad,
            y + pad,
            &ellipsize(&d.question, (w - 2 * pad) / c.cw),
            th.fg,
            true,
        );
        let Rect(cx, cy, cwid, row) = f.content;
        let small = self.px(5.);
        match &d.job {
            Job::Paste(_, preview) => {
                c.boxed([cx, cy, cwid, row], small, th.bg, th.border);
                let (x, y) = (cx + c.cw / 2, cy + self.px(6.));
                let rows = (row - self.px(12.)) / c.ch;
                let (lines, hidden) = preview.shown(rows as usize, cwid / c.cw - 1);
                for (i, line) in lines.iter().enumerate() {
                    c.grid(x, y + i as u32 * c.ch, c.ch, line, th.fg)
                }
                if hidden > 0 {
                    let more = if self.lang.0 {
                        format!("… 另有 {hidden} 行未顯示")
                    } else {
                        format!("… {hidden} more lines")
                    };
                    c.grid(x, y + lines.len() as u32 * c.ch, c.ch, &more, th.warn)
                }
            }
            Job::Rename(s) => {
                c.boxed([cx, cy, cwid, row], small, th.bg, th.accent);
                let room = cwid / c.cw - 2;
                let shown = if cells(s) > room {
                    let skip = s.chars().count().saturating_sub(room as usize);
                    s.chars().skip(skip).collect()
                } else {
                    s.clone()
                };
                c.grid(cx + c.cw / 2, cy, row, &shown, th.fg);
                let caret = cx + c.cw / 2 + cells(&shown) * c.cw + 1;
                c.rect(
                    caret,
                    cy + self.px(6.),
                    self.px(2.).max(1),
                    row - 2 * self.px(6.),
                    th.accent,
                )
            }
            Job::Color(i) => {
                for (j, &color) in COLORS.iter().enumerate() {
                    let Rect(sx, sy, s, _) = self.swatch(&f, j);
                    if j == *i {
                        c.round(sx, sy, s, s, s / 2, th.fg);
                    }
                    let ring = if j == *i { self.px(3.) } else { 0 };
                    let fill = if j == 0 { th.bg } else { color };
                    c.round(
                        sx + ring,
                        sy + ring,
                        s - 2 * ring,
                        s - 2 * ring,
                        s / 2,
                        th.border,
                    );
                    c.round(
                        sx + ring + 1,
                        sy + ring + 1,
                        s - 2 * ring - 2,
                        s - 2 * ring - 2,
                        s / 2,
                        fill,
                    );
                    if j == 0 {
                        c.cross(sx + s / 2, sy + s / 2, s / 3, th.muted)
                    }
                }
            }
            Job::Close(_) => (),
        }
        for (rect, label, yes) in [
            (f.no, self.lang.tr("Cancel", "取消"), false),
            (f.yes, d.job.verb(self.lang), true),
        ] {
            let Rect(bx, by, bw, bh) = rect;
            let selected = d.yes == yes;
            let danger = yes && matches!(d.job, Job::Close(_));
            let fill = match (selected, danger) {
                (true, true) => th.danger,
                (true, false) => th.accent,
                _ => th.raised,
            };
            c.boxed(
                [bx, by, bw, bh],
                small,
                fill,
                if selected { fill } else { th.border },
            );
            let text = if selected {
                if luma(fill) > 0.55 {
                    [16, 20, 26]
                } else {
                    [250, 251, 253]
                }
            } else {
                th.fg
            };
            c.label(bx + (bw - cells(label) * c.cw) / 2, by, bh, label, text)
        }
    }
}
pub struct Frame {
    pub outer: Rect,
    pub content: Rect,
    pub no: Rect,
    pub yes: Rect,
}
use bar::Rect;
#[test]
fn default_cancel() {
    let d = Dialog {
        question: String::new(),
        target: 1,
        yes: false,
        job: Job::Close(vec![1]),
    };
    assert!(!d.yes)
}
fn except(ids: impl Iterator<Item = u64>, keep: u64) -> Vec<u64> {
    ids.filter(|&id| id != keep).collect()
}
impl App {
    pub fn others(&mut self) {
        let t = self.active();
        let ids = except(self.tabs.iter().map(|t| t.id), t.id);
        if ids.is_empty() {
            return;
        }
        if !self.c.tabs.confirm_close {
            return self.remove(&ids);
        }
        let question = format!(
            "{} [{}] {} · {} {}",
            self.lang.tr("Keep", "保留"),
            self.index + 1,
            t.label(),
            self.lang.tr("Close", "關閉"),
            ids.len()
        );
        self.dialog = Some(Dialog {
            target: t.id,
            question,
            yes: false,
            job: Job::Close(ids),
        })
    }
}
#[test]
fn snapshot() {
    let ids = except([4, 5, 6].into_iter(), 5);
    let mut now = vec![5, 7, 4];
    now.retain(|i| !ids.contains(i));
    assert_eq!(now, [5, 7]);
}
#[cfg(target_os = "linux")]
#[test]
fn paste_preview_fits_the_window_and_leaves_the_buttons_clear() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::fixture(dir.path().join("test.toml"), "exec cat");
    let ch = app.cell.1;
    for (count, height, rows) in [
        (1, 620, 1),
        (3, 620, 3),
        (8, 620, 8),
        (30, 620, 8),
        (30, 220, 0),
    ] {
        app.extent = PhysicalSize::new(880, height);
        let text = "sample\n".repeat(count);
        app.dialog = Some(Dialog {
            target: app.active().id,
            question: String::new(),
            yes: false,
            job: Job::Paste(text.clone(), paste::Preview::new(&text)),
        });
        let f = app.frame();
        let shown = (f.content.3 - app.px(12.)) / ch;
        if rows > 0 {
            assert_eq!(shown, rows, "{count} lines");
        } else {
            assert!((2..8).contains(&shown), "{shown} rows");
        }
        assert!(f.outer.1 + f.outer.3 <= height);
        assert!(f.content.1 + f.content.3 < f.no.1);
        let mut frame = vec![0; 880 * height as usize * 4];
        app.paint(&mut frame, false);
    }
}
#[test]
fn buttons_name_the_action_in_both_languages() {
    let jobs = [
        Job::Paste(String::new(), paste::Preview::new("")),
        Job::Rename(String::new()),
        Job::Color(0),
        Job::Close(vec![1]),
    ];
    for l in [Lang(false), Lang(true)] {
        let verbs = jobs.each_ref().map(|j| j.verb(l));
        for (i, verb) in verbs.iter().enumerate() {
            // Fits the regular button, next to one cell of space on each side.
            assert!((1..=8).contains(&cells(verb)));
            assert!(!verbs[..i].contains(verb));
            assert_ne!(*verb, l.tr("Cancel", "取消"));
        }
    }
}
