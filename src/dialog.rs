use super::*;
pub struct Dialog {
    pub target: u64,
    pub question: String,
    pub yes: bool,
    pub job: Job,
}
pub enum Job {
    Close(Vec<u64>),
}
impl App {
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
                self.active().title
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
        match k {
            "escape" => return,
            "left" | "right" | "tab" => d.yes = !d.yes,
            "enter" => {
                if d.yes {
                    match d.job {
                        Job::Close(ids) => self.remove(&ids),
                    }
                }
                return;
            }
            _ => (),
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
