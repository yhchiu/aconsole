use super::*;
use aconsole::pipe::Pipe;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
pub type Read = (u64, Receiver<Result<String, arboard::Error>>);
pub struct Paste {
    data: Vec<u8>,
    offset: usize,
    replies: Vec<u8>,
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
            replies: Vec::new(),
        }
    }
    pub fn started(&self) -> bool {
        self.offset != 0
    }
    // Preserve the existing VT reply limit and keep replies outside the
    // bracketed payload even when the PTY writer drains concurrently.
    pub fn reply(&mut self, p: &Pipe, bytes: &[u8]) {
        if self.replies.len() + bytes.len() <= Self::REPLY_LIMIT.min(MIB - p.stats().0) {
            self.replies.extend_from_slice(bytes);
        }
    }
    const REPLY_LIMIT: usize = 65536;
    pub fn pump(&mut self, p: &Pipe) -> bool {
        // Reserve reply capacity inside the same per-tab input budget.
        let n = (MIB - Self::REPLY_LIMIT)
            .saturating_sub(p.stats().0)
            .min(self.data.len() - self.offset);
        if n > 0 && p.push(&self.data[self.offset..self.offset + n]) {
            self.offset += n
        }
        self.offset == self.data.len() && (self.replies.is_empty() || p.push(&self.replies))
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
    fn paste_target(&self, id: u64) -> bool {
        self.focused
            && self.display_available()
            && self.settings.is_none()
            && self.dialog.is_none()
            && self.menu.is_none()
            && self.find.is_none()
            && self
                .tabs
                .get(self.index)
                .is_some_and(|t| t.id == id && t.io.is_some() && t.paste.is_none())
    }
    pub fn paste(&mut self) {
        if self.read.is_some() || !self.paste_target(self.active().id) {
            return;
        }
        let (tx, rx) = channel();
        let wake = self.wake.clone();
        self.read = Some((self.active().id, rx));
        std::thread::spawn(move || {
            let text = arboard::Clipboard::new().and_then(|mut c| c.get_text());
            let _ = tx.send(text);
            wake();
        });
    }
    pub fn receive(&mut self) {
        let Some((id, rx)) = &self.read else { return };
        let text = match rx.try_recv() {
            Ok(result) => result.ok(),
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => None,
        };
        let id = *id;
        self.read = None;
        if !self.paste_target(id) {
            return;
        }
        let Some(text) = text else {
            return self.toast_as(
                self.lang.tr("Cannot read clipboard", "無法讀取剪貼簿"),
                Tone::Error,
            );
        };
        match validate(&text, &self.c.clipboard, self.lang) {
            Err(msg) => self.toast_as(msg, Tone::Error),
            Ok(false) => self.deliver(id, text),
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
    pub fn deliver(&mut self, id: u64, text: String) {
        if !self.paste_target(id) {
            return;
        }
        self.release_mouse();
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
    assert!(!paste.pump(&p));
    paste.reply(&p, b"reply");
    assert!(p.stats().0 + paste.replies.len() <= MIB);
    let mut all = vec![];
    while !paste.pump(&p) {
        all.extend(p.take(100000))
    }
    all.extend(p.take(MIB));
    assert_eq!(all, format!("\x1b[200~{data}\x1b[201~reply").into_bytes())
}
