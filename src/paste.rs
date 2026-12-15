use super::*;
use aconsole::pipe::Pipe;
use std::sync::mpsc::{Receiver, channel};
pub type Read = (u64, Receiver<Option<String>>);
pub struct Paste {
    data: Vec<u8>,
    offset: usize,
}
impl Paste {
    fn new(mut text: String, bracket: bool) -> Self {
        if bracket {
            text.insert_str(0, "\x1b[200~");
            text.push_str("\x1b[201~")
        }
        Self {
            data: text.into_bytes(),
            offset: 0,
        }
    }
    pub fn pump(&mut self, p: &Pipe) -> bool {
        let n = (MIB - p.stats().0).min(self.data.len() - self.offset);
        if n > 0 && p.push(&self.data[self.offset..self.offset + n]) {
            self.offset += n
        }
        self.offset == self.data.len()
    }
}
fn validate(s: &str, c: &config::Clipboard, l: Lang) -> Result<bool, &'static str> {
    if s.len() > copy::LIMIT {
        return Err(l.tr("Paste exceeds 8 MiB", "貼上超過 8 MiB"));
    }
    if s.chars()
        .any(|x| x.is_control() && !matches!(x, '\t' | '\r' | '\n'))
    {
        return Err(l.tr("Paste contains control characters", "貼上含控制字元"));
    }
    Ok(c.confirm_large_paste && s.len() > c.large_paste_threshold
        || c.confirm_multiline_paste && s.contains(['\r', '\n']))
}
impl App {
    pub fn paste(&mut self) {
        if self.read.is_some() || self.active().paste.is_some() || self.active().io.is_none() {
            return;
        }
        let (tx, rx) = channel();
        let wake = self.wake.clone();
        self.read = Some((self.active().id, rx));
        std::thread::spawn(move || {
            let text = arboard::Clipboard::new()
                .and_then(|mut c| c.get_text())
                .ok();
            let _ = tx.send(text);
            wake();
        });
    }
    pub fn receive(&mut self) {
        let Some((id, rx)) = &self.read else { return };
        let Ok(text) = rx.try_recv() else { return };
        let id = *id;
        self.read = None;
        if self.tabs.is_empty()
            || self.active().id != id
            || !self.focused
            || self.dialog.is_some()
            || self.menu.is_some()
        {
            return;
        }
        let Some(text) = text else {
            return self.toast(self.lang.tr("Cannot read clipboard", "無法讀取剪貼簿"));
        };
        match validate(&text, &self.c.clipboard, self.lang) {
            Err(msg) => self.toast(msg),
            Ok(false) => self.deliver(text),
            Ok(true) => {
                let count = text.matches(['\n', '\r']).count() + 1 - text.matches("\r\n").count();
                let preview: String = text
                    .chars()
                    .take(44)
                    .map(|c| match c {
                        '\r' => '␍',
                        '\n' => '↵',
                        '\t' => '→',
                        _ => c,
                    })
                    .collect();
                let question = format!(
                    "{} · {count} {} · {} B",
                    self.lang.tr("Paste?", "貼上？"),
                    self.lang.tr("lines", "行"),
                    text.len()
                );
                self.dialog = Some(dialog::Dialog {
                    target: id,
                    question,
                    yes: false,
                    job: dialog::Job::Paste(text, preview),
                });
                self.dirty = true;
            }
        }
    }
    pub fn deliver(&mut self, text: String) {
        if !self.focused {
            return;
        }
        let t = self.tab();
        if let Some(io) = &t.io {
            let mut p = Paste::new(
                text,
                t.screen.term.mode().contains(TermMode::BRACKETED_PASTE),
            );
            if !p.pump(&io.input) {
                t.paste = Some(p)
            }
        }
    }
}
#[test]
fn wrapped() {
    let c = Config::safe();
    for bad in ["\0", "\x1b[0m", "\u{85}"] {
        assert!(validate(bad, &c.clipboard, Lang(false)).is_err())
    }
    assert_eq!(validate("x\n", &c.clipboard, Lang(true)), Ok(true));
    let data = "x".repeat(2 * MIB);
    let mut paste = Paste::new(data.clone(), true);
    let p = Pipe::default();
    let mut all = vec![];
    while !paste.pump(&p) {
        all.extend(p.take(100000))
    }
    all.extend(p.take(MIB));
    assert_eq!(all, format!("\x1b[200~{data}\x1b[201~").into_bytes())
}
