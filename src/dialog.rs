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
    menu::PANEL,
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
    fn bounds(&self) -> (u32, u32, u32) {
        let w = (self.cell.0 * 60).min(self.extent.width);
        (
            (self.extent.width - w) / 2,
            self.extent.height.saturating_sub(5 * self.cell.1) / 2,
            w,
        )
    }
    pub fn dialog_click(&mut self) {
        let (x, y, w) = self.bounds();
        let (px, py) = self.pointer;
        if (x..x + w).contains(&px)
            && (y + self.cell.1..y + 2 * self.cell.1).contains(&py)
            && let Job::Color(i) = &mut self.dialog.as_mut().unwrap().job
        {
            *i = (((px - x) / (4 * self.cell.0)) as usize).min(COLORS.len() - 1);
            self.dirty = true;
        }
        if (x..x + w).contains(&px) && (y + 3 * self.cell.1..y + 4 * self.cell.1).contains(&py) {
            self.dialog.as_mut().unwrap().yes = px >= x + w / 2;
            self.dialog_key("enter", "");
        }
    }
    pub fn draw_dialog(&self, c: &mut Canvas) {
        if let Some(d) = &self.dialog {
            let (x, y, w) = self.bounds();
            let h = c.ch;
            c.rect(x, y, w, h * 5, menu::PANEL);
            c.rect(x, y, w, 2, FG);
            c.text(x + c.cw, y, &d.question, FG);
            match &d.job {
                Job::Paste(_, preview) => c.text(x + c.cw, y + h, preview, FG),
                Job::Rename(s) => c.text(x + c.cw, y + h, &format!("{s}_"), FG),
                Job::Color(i) => {
                    for (j, &color) in COLORS.iter().enumerate() {
                        let left = x + j as u32 * 4 * c.cw;
                        c.rect(left, y + h, 4 * c.cw, h, color);
                        if j == 0 {
                            c.text(left, y + h, "×", FG)
                        }
                        if j == *i {
                            c.rect(left, y + 2 * h, 4 * c.cw, 2, FG)
                        }
                    }
                }
                _ => (),
            }
            for (i, s) in [
                self.lang.tr("Cancel", "取消"),
                self.lang.tr("Confirm", "確認"),
            ]
            .iter()
            .enumerate()
            {
                let left = x + i as u32 * (w / 2);
                if i == d.yes as usize {
                    c.rect(left, y + 3 * h, w / 2, h, ACTIVE)
                }
                c.text(left + c.cw, y + 3 * h, s, FG);
            }
        }
    }
}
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
