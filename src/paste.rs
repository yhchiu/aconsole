use super::*;
pub mod snippet;
use aconsole::pipe::Pipe;
use std::rc::Rc;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
pub type Read = (u64, Receiver<Result<String, arboard::Error>>);
// Only the GUI thread schedules paste chunks. Keep one allocation for the
// text and delimiters even when recipients use different terminal modes.
struct Payload {
    bytes: Rc<Vec<u8>>,
    padding: usize,
}
impl Payload {
    fn new(mut text: String, bracket: bool) -> Self {
        const START: &str = "\x1b[200~";
        const END: &str = "\x1b[201~";
        if bracket {
            text.reserve_exact(START.len() + END.len());
            text.insert_str(0, START);
            text.push_str(END);
        }
        Self {
            bytes: Rc::new(text.into_bytes()),
            padding: if bracket { START.len() } else { 0 },
        }
    }
    fn recipient(&self, bracket: bool) -> Paste {
        let trim = if bracket { 0 } else { self.padding };
        Paste {
            data: self.bytes.clone(),
            trim,
            sequence: None,
            offset: 0,
            replies: Vec::new(),
        }
    }
}
pub struct Paste {
    data: Rc<Vec<u8>>,
    sequence: Option<snippet::Progress>,
    trim: usize,
    offset: usize,
    replies: Vec<u8>,
}
impl Paste {
    pub fn started(&self) -> bool {
        self.offset != 0 || self.sequence.as_ref().is_some_and(|s| s.next > 0)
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
        let remaining = &self.data[self.trim + self.offset..self.data.len() - self.trim];
        let n = (MIB - Self::REPLY_LIMIT)
            .saturating_sub(p.stats().0)
            .min(remaining.len());
        if n > 0 && p.push(&remaining[..n]) {
            self.offset += n
        }
        self.offset + 2 * self.trim == self.data.len()
            && (self.replies.is_empty() || p.push(&self.replies))
    }
}
/// The start of a paste, line by line, for the confirmation dialog.
pub struct Preview {
    /// Text and line-break symbol of the first lines.
    lines: Vec<(String, &'static str)>,
    total: usize,
}
impl Preview {
    pub const LINES: usize = 8;
    /// More than any dialog can show, so a longer line always ends with "…".
    const CHARS: usize = 256;
    pub fn new(text: &str) -> Self {
        const BREAKS: [char; 2] = ['\r', '\n'];
        let breaks = text.matches(BREAKS).count() - text.matches("\r\n").count();
        let mut lines = vec![];
        let mut rest = text;
        while !rest.is_empty() && lines.len() < Self::LINES {
            let end = rest.find(BREAKS).unwrap_or(rest.len());
            let (line, tail) = rest.split_at(end);
            let (mark, skip) = match tail.as_bytes() {
                [b'\r', b'\n', ..] => ("↵", 2),
                [b'\n', ..] => ("↵", 1),
                [b'\r', ..] => ("␍", 1),
                _ => ("", 0),
            };
            let mut chars = line.chars();
            let mut shown: String = chars
                .by_ref()
                .take(Self::CHARS)
                .map(|c| if c == '\t' { '→' } else { c })
                .collect();
            if chars.next().is_some() {
                shown.push('…')
            }
            lines.push((shown, mark));
            rest = &tail[skip..];
        }
        Self {
            lines,
            // A final line break ends the last line instead of starting another.
            total: breaks + usize::from(!text.ends_with(BREAKS)),
        }
    }
    /// Width of the longest line, in cells.
    pub fn width(&self) -> u32 {
        self.lines
            .iter()
            .map(|(s, mark)| cells(s) + cells(mark))
            .max()
            .unwrap_or(0)
    }
    /// Rows needed when at most `room` fit.
    pub fn rows(&self, room: usize) -> usize {
        self.total.min(room.clamp(2, Self::LINES))
    }
    /// The lines for `rows` rows, cut to `width` cells, and how many lines are left out.
    /// Leaving any out takes the last row for a message.
    pub fn shown(&self, rows: usize, width: u32) -> (Vec<String>, usize) {
        let n = if self.total > rows { rows - 1 } else { rows };
        let lines = self.lines.iter().take(n);
        let cut = lines
            .map(|(s, mark)| ellipsize(s, width.saturating_sub(cells(mark))) + mark)
            .collect();
        (cut, self.total - n)
    }
}
pub fn validate(s: &str, c: &config::Clipboard, l: Lang) -> Result<bool, &'static str> {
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
            && self.dialog.is_none()
            && self.menu.is_none()
            && self.list.is_none()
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
                let preview = Preview::new(&text);
                let question = format!(
                    "{} · {} {} · {} B",
                    self.lang.tr("Paste?", "貼上？"),
                    preview.total,
                    match preview.total {
                        1 => self.lang.tr("line", "行"),
                        _ => self.lang.tr("lines", "行"),
                    },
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
        #[cfg(any(windows, test))]
        self.release_keys();
        self.release_mouse();
        if !text.is_empty() {
            self.clear_mouse_selection();
        }
        let pad = self.sync_input.member(self.active())
            || self
                .active()
                .screen
                .term
                .mode()
                .contains(TermMode::BRACKETED_PASTE);
        let payload = Payload::new(text, pad);
        self.deliver_input(|app, i| {
            let t = &mut app.tabs[i];
            let Some(io) = &t.io else { return false };
            let mut p = payload.recipient(t.screen.term.mode().contains(TermMode::BRACKETED_PASTE));
            if !p.pump(&io.input) {
                t.paste = Some(p)
            }
            true
        });
    }
}
#[test]
fn shared_text_has_independent_modes_progress_and_replies() {
    let text = "abc".repeat(MIB / 2);
    let payload = Payload::new(text.clone(), true);
    let mut slow = payload.recipient(false);
    let mut fast = payload.recipient(true);
    let weak = Rc::downgrade(&payload.bytes);
    drop(payload);
    assert_eq!(weak.strong_count(), 2);
    let a = Pipe::default();
    let b = Pipe::default();
    assert!(a.push(&vec![0; MIB]));
    assert!(!slow.pump(&a) && !slow.started());
    assert!(!fast.pump(&b) && fast.started());
    fast.reply(&b, b"ok");
    let mut wrapped = b.take(MIB);
    assert!(fast.pump(&b));
    wrapped.extend(b.take(MIB));
    assert_eq!(wrapped, format!("\x1b[200~{text}\x1b[201~ok").as_bytes());
    drop(fast);
    a.take(MIB);
    assert!(!slow.pump(&a));
    let mut plain = a.take(MIB);
    assert!(slow.pump(&a));
    plain.extend(a.take(MIB));
    assert_eq!(plain, text.as_bytes());
    drop(slow);
    assert!(weak.upgrade().is_none());
}

#[test]
fn wrapped() {
    let c = Config::safe();
    for bad in ["\0", "\x1b[0m", "\u{85}"] {
        assert!(validate(bad, &c.clipboard, Lang(false)).is_err())
    }
    assert_eq!(validate("x\n", &c.clipboard, Lang(true)), Ok(true));
    let data = "x".repeat(2 * MIB);
    let mut paste = Payload::new(data.clone(), true).recipient(true);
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
#[test]
fn preview_counts_lines_and_never_hides_text_silently() {
    let shown = |text: &str| {
        let p = Preview::new(text);
        let (lines, hidden) = p.shown(p.rows(usize::MAX), 100);
        assert_eq!(lines.len() + hidden, p.total);
        (lines, hidden)
    };
    let list = |lines: &[&str]| lines.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    assert_eq!(shown("a\nb\nc\n"), (list(&["a↵", "b↵", "c↵"]), 0));
    assert_eq!(
        shown("a\r\n\tb\r\n\r\nc"),
        (list(&["a↵", "→b↵", "↵", "c"]), 0)
    );
    assert_eq!(shown("a\rb\r"), (list(&["a␍", "b␍"]), 0));
    assert_eq!(shown("\n"), (list(&["↵"]), 0));
    // The end of a command past the old limit of 44 characters is visible.
    let long = format!("echo {}; rm -rf build", "x".repeat(50));
    assert_eq!(shown(&long).0[0], long);
    // Anything longer says so and still shows its line break.
    for width in [120, 300] {
        let (lines, _) = shown(&format!("{}\nb", "x".repeat(width)));
        assert_eq!(cells(&lines[0]), 100);
        assert!(lines[0].ends_with("…↵"));
    }
    // Text without any width cannot pass as an empty line.
    assert!(shown(&"\u{200b}".repeat(300)).0[0].ends_with('…'));
    let many = "x\n".repeat(20);
    let (lines, hidden) = shown(&many);
    assert_eq!((lines.len(), hidden), (Preview::LINES - 1, 13));
    assert_eq!(shown(&"x\n".repeat(8)).1, 0);
    let p = Preview::new(&many);
    assert_eq!((p.rows(0), p.shown(2, 9).1), (2, 19));
}
