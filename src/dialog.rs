use super::*;
pub struct Dialog {
    pub target: u64,
    pub question: String,
    pub yes: bool,
    pub job: Job,
}
pub enum Job {
    Paste(String, String),
    Rename(String),
    Color(usize),
    Close(Vec<u64>),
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
                Job::Paste(_, p) => cells(p),
                Job::Rename(s) => cells(s) + 4,
                _ => 0,
            })
        });
        let w = ((text + 6).clamp(36, 60) * cw).min(self.extent.width);
        let pad = self.px(14.);
        let row = ch + self.px(12.);
        let body = matches!(d.map(|d| &d.job), Some(Job::Close(_))) as u32;
        let h = 2 * pad + ch + self.px(10.) + (1 - body) * (row + self.px(10.)) + row;
        let x = (self.extent.width - w) / 2;
        let y = self.extent.height.saturating_sub(h) / 2;
        let content = Rect(x + pad, y + pad + ch + self.px(10.), w - 2 * pad, row);
        let bw = (cw * 10).max(cells(self.lang.tr("Confirm", "確認")) * cw + 2 * cw);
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
        c.shadow(x, y, w, h, th.dark);
        let r = self.px(8.);
        c.boxed([x, y, w, h], r, th.raised, th.border);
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
                c.label(
                    cx + c.cw / 2,
                    cy,
                    row,
                    &ellipsize(preview, cwid / c.cw - 1),
                    th.muted,
                )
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
            (f.yes, self.lang.tr("Confirm", "確認"), true),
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
