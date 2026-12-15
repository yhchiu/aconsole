use crate::Size;
use alacritty_terminal::{
    Term,
    event::{Event, EventListener},
    term::{Config, Osc52},
    vte::ansi::Processor,
};
use std::{cell::RefCell, rc::Rc};
pub const MIB: usize = 1 << 20;
#[derive(Default)]
pub struct Events {
    pub title: Option<String>,
    pub bell: bool,
    pub reply: String,
    pub directory: Option<String>,
    pub clipboard: Option<Vec<u8>>,
}
#[derive(Clone, Default)]
pub struct Listener(pub Rc<RefCell<Events>>);
impl EventListener for Listener {
    fn send_event(&self, e: Event) {
        let mut out = self.0.borrow_mut();
        match e {
            Event::Title(t) => out.title = Some(t),
            Event::ResetTitle => out.title = Some(String::new()),
            Event::Bell => out.bell = true,
            Event::PtyWrite(s) if out.reply.len() + s.len() <= 65536 => out.reply.push_str(&s),
            _ => (),
        }
    }
}
pub struct Screen {
    pub term: Term<Listener>,
    pub events: Listener,
    parser: Processor,
    escape: bool,
    control: Option<u8>,
    data: Vec<u8>,
    overflow: bool,
    pub discarded: usize,
}
impl Screen {
    pub fn new(size: Size, lines: usize, words: String) -> Self {
        let events = Listener::default();
        let term = Term::new(
            Config {
                scrolling_history: lines,
                semantic_escape_chars: words,
                osc52: Osc52::Disabled,
                ..Default::default()
            },
            &size,
            events.clone(),
        );
        Self {
            term,
            events,
            parser: Processor::new(),
            escape: false,
            control: None,
            data: vec![],
            overflow: false,
            discarded: 0,
        }
    }
    fn osc(&mut self) {
        let data = std::mem::take(&mut self.data);
        if let Some(dir) = data.strip_prefix(b"7;") {
            self.events.0.borrow_mut().directory = String::from_utf8(dir.to_vec()).ok();
        } else if let Some(request) = data.strip_prefix(b"52;") {
            self.events.0.borrow_mut().clipboard = Some(request.to_vec());
        } else {
            self.parser.advance(&mut self.term, b"\x1b]");
            self.parser.advance(&mut self.term, &data);
            self.parser.advance(&mut self.term, b"\x07");
        }
    }
    // Do not expose an unterminated string to vte's growable OSC buffer.
    pub fn feed(&mut self, bytes: &[u8]) {
        let mut start = 0;
        for (i, &b) in bytes.iter().enumerate() {
            if let Some(kind) = self.control {
                start = i + 1;
                if matches!(b, 24 | 26) || b == 7 && kind == b']' || self.escape && b == b'\\' {
                    if !self.overflow && kind == b']' && !matches!(b, 24 | 26) {
                        self.osc()
                    }
                    self.data.clear();
                    self.control = None;
                    self.escape = false;
                    self.overflow = false;
                } else if b == 27 {
                    self.escape = true
                } else if !self.overflow {
                    if self.data.len() == 2 * MIB || self.escape {
                        self.overflow = true;
                        self.discarded += 1;
                        self.data = vec![]
                    } else if kind == b']' {
                        self.data.push(b)
                    }
                    self.escape = false;
                } else {
                    self.escape = false
                }
            } else if self.escape {
                self.escape = false;
                start = i + 1;
                if matches!(b, b']' | b'P' | b'_' | b'^') {
                    self.control = Some(b)
                } else if b == 27 {
                    self.escape = true
                } else {
                    self.parser.advance(&mut self.term, &[27, b]);
                }
            } else if b == 27 {
                self.parser.advance(&mut self.term, &bytes[start..i]);
                self.escape = true;
                start = i + 1;
            }
        }
        self.parser.advance(&mut self.term, &bytes[start..]);
        self.parser.stop_sync(&mut self.term);
    }
}
#[test]
fn wraps_and_limits() {
    use alacritty_terminal::{
        index::{Column, Line},
        term::cell::Flags,
    };
    for prefix in ["", "\x1b[?1049h"] {
        let mut s = Screen::new(Size(80, 10), 100, String::new());
        s.feed(prefix.as_bytes());
        s.feed(&[b'x'; 161]);
        s.feed(b"\r\n");
        s.feed(&[b'y'; 80]);
        s.feed(b"\r\n");
        for i in [0, 1, 3] {
            assert_eq!(
                s.term.grid()[Line(i)][Column(79)]
                    .flags
                    .contains(Flags::WRAPLINE),
                i != 3
            );
        }
        for start in [b"\x1b]", b"\x1bP"] {
            s.feed(start);
            s.feed(&vec![b'a'; 3 * MIB]);
            assert!(s.data.capacity() <= 2 * MIB);
            s.feed(b"\x1b");
            s.feed(b"\\z");
        }
        assert_eq!(s.term.grid()[Line(4)][Column(1)].c, 'z');
    }
}
