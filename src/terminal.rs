use crate::Size;
use alacritty_terminal::{
    Term,
    event::{Event, EventListener},
    grid::Dimensions,
    index::Point,
    term::{Config, Osc52, cell::Flags},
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
    backarrow: bool,
    win32_input: bool,
    // A reset and a new request can arrive in the same PTY read.
    pub win32_input_ended: bool,
}
impl Events {
    /// Drain pending events without resetting the mode used for DECRQM replies.
    pub fn take(&mut self) -> Self {
        let pending = std::mem::take(self);
        self.backarrow = pending.backarrow;
        self.win32_input = pending.win32_input;
        pending
    }

    fn set_win32_input(&mut self, enabled: bool) {
        self.win32_input_ended |= self.win32_input && !enabled;
        self.win32_input = enabled;
    }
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
            Event::PtyWrite(s) if out.reply.len() + s.len() <= 65536 => {
                // Keep the VT parser’s reply order and size for modes it does not track.
                let reply = match (s.as_str(), out.backarrow) {
                    ("\x1b[?67;0$y", true) => "\x1b[?67;1$y",
                    ("\x1b[?67;0$y", false) => "\x1b[?67;2$y",
                    ("\x1b[?9001;0$y", _) if cfg!(windows) => {
                        if out.win32_input {
                            "\x1b[?9001;1$y"
                        } else {
                            "\x1b[?9001;2$y"
                        }
                    }
                    _ => &s,
                };
                out.reply.push_str(reply);
            }
            _ => (),
        }
    }
}

// Observe only the private mode list after CSI, across arbitrary PTY chunks.
// The screen already separates escape sequences and filters string payloads.
#[derive(Default)]
enum PrivateModeSequence {
    #[default]
    Idle,
    Csi,
    Private {
        param: u16,
        backarrow: bool,
        win32_input: bool,
        count: u8,
    },
}
impl PrivateModeSequence {
    fn consume(&mut self, bytes: &[u8], events: &Listener) {
        for &byte in bytes {
            match (&mut *self, byte) {
                (Self::Idle, _) => break,
                (_, 0..=23 | 25 | 28..=31 | 127) => continue,
                (Self::Csi, b'?') => {
                    *self = Self::Private {
                        param: 0,
                        backarrow: false,
                        win32_input: false,
                        count: 1,
                    };
                }
                (Self::Private { param, .. }, b'0'..=b'9') => {
                    *param = param
                        .saturating_mul(10)
                        .saturating_add(u16::from(byte - b'0'));
                }
                (
                    Self::Private {
                        param,
                        backarrow,
                        win32_input,
                        count,
                    },
                    b';' | b'h' | b'l',
                ) => {
                    *backarrow |= *param == 67;
                    *win32_input |= *param == 9001;
                    if byte == b';' && *count < 32 {
                        *param = 0;
                        *count += 1;
                        continue;
                    }
                    if byte != b';' {
                        if *backarrow {
                            events.0.borrow_mut().backarrow = byte == b'h';
                        }
                        if *win32_input {
                            events.0.borrow_mut().set_win32_input(byte == b'h');
                        }
                    }
                    *self = Self::Idle;
                    break;
                }
                _ => {
                    *self = Self::Idle;
                    break;
                }
            }
        }
    }
}
pub struct Screen {
    pub selected_all: bool,
    pub links: Links,
    pub term: Term<Listener>,
    pub events: Listener,
    parser: Processor,
    private_mode: PrivateModeSequence,
    escape: bool,
    control: Option<u8>,
    data: Vec<u8>,
    overflow: bool,
    pub control_high: usize,
    pub discarded: usize,
}
impl Screen {
    pub fn wide_at(&self, point: Point) -> bool {
        let row = &self.term.grid()[point.line];
        let col = point.column;
        col.0 + 1 < row.len()
            && row[col].flags.contains(Flags::WIDE_CHAR)
            && row[col + 1].flags.contains(Flags::WIDE_CHAR_SPACER)
    }

    pub fn character_start(&self, mut point: Point) -> Point {
        if point.column.0 > 0 && self.wide_at(Point::new(point.line, point.column - 1)) {
            point.column -= 1;
        }
        point
    }

    // alacritty exposes only the active grid. Move the alternate viewport aside
    // so swap_alt cannot clear it when returning from a primary-history read.
    pub fn with_primary<T>(&mut self, f: impl FnOnce(&mut Self) -> T) -> T {
        use alacritty_terminal::{grid::Grid, term::TermMode};
        if !self.term.mode().contains(TermMode::ALT_SCREEN) {
            return f(self);
        }
        let selection = self.term.selection.take();
        let empty = Grid::new(self.term.screen_lines(), self.term.columns(), 0);
        let active = std::mem::replace(self.term.grid_mut(), empty);
        self.term.swap_alt();
        let result = f(self);
        self.term.swap_alt();
        *self.term.grid_mut() = active;
        self.term.selection = selection;
        result
    }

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
            selected_all: false,
            links: Links::default(),
            events,
            parser: Processor::new(),
            private_mode: PrivateModeSequence::Idle,
            escape: false,
            control: None,
            data: vec![],
            overflow: false,
            control_high: 0,
            discarded: 0,
        }
    }
    fn osc(&mut self) {
        let data = std::mem::take(&mut self.data);
        if let Some(payload) = data.strip_prefix(b"8;") {
            let key = payload
                .iter()
                .position(|&b| b == b';')
                .and_then(|i| std::str::from_utf8(&payload[i + 1..]).ok())
                .filter(|u| !u.is_empty() && u.len() <= 8192)
                .map(|u| self.links.insert(u.into()))
                .unwrap_or_default();
            self.parser
                .advance(&mut self.term, format!("\x1b]8;;{key}\x07").as_bytes());
        } else if let Some(dir) = data.strip_prefix(b"7;") {
            self.events.0.borrow_mut().directory = String::from_utf8(dir.to_vec()).ok();
        } else if let Some(request) = data.strip_prefix(b"52;") {
            self.events.0.borrow_mut().clipboard = Some(request.to_vec());
        } else {
            self.parser.advance(&mut self.term, b"\x1b]");
            self.parser.advance(&mut self.term, &data);
            self.parser.advance(&mut self.term, b"\x07");
        }
    }
    pub fn backarrow(&self) -> bool {
        self.events.0.borrow().backarrow
    }

    pub fn win32_input(&self) -> bool {
        self.events.0.borrow().win32_input
    }

    fn advance(&mut self, bytes: &[u8]) {
        self.private_mode.consume(bytes, &self.events);
        self.parser.advance(&mut self.term, bytes);
    }

    // Do not expose an unterminated string to vte's growable OSC buffer.
    pub fn feed(&mut self, bytes: &[u8]) {
        let mut start = 0;
        for (i, &b) in bytes.iter().enumerate() {
            if let Some(kind) = self.control {
                start = i + 1;
                if matches!(b, 24 | 26) || b == 7 && kind == b']' || self.escape && b == b'\\' {
                    self.control_high = self.control_high.max(self.data.len());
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
                        self.control_high = self.control_high.max(self.data.len());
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
                    match b {
                        b'[' => self.private_mode = PrivateModeSequence::Csi,
                        b'c' => {
                            let mut events = self.events.0.borrow_mut();
                            events.backarrow = false;
                            events.set_win32_input(false);
                        }
                        _ => (),
                    }
                    self.parser.advance(&mut self.term, &[27, b]);
                }
            } else if b == 27 {
                self.advance(&bytes[start..i]);
                self.private_mode = PrivateModeSequence::Idle;
                self.escape = true;
                start = i + 1;
            }
        }
        self.advance(&bytes[start..]);
        self.control_high = self.control_high.max(self.data.len());
        self.parser.stop_sync(&mut self.term);
        self.discard_evicted_selection();
    }

    // Alacritty rotates both endpoints with the output, but to_range clamps
    // a partially evicted selection to the oldest remaining row. Discard it
    // before a drag or a copy can mistake that row for the original text.
    pub(crate) fn discard_evicted_selection(&mut self) {
        if let Some(selection) = &self.term.selection {
            if !selection.intersects_range(..self.term.topmost_line()) {
                return;
            }
            self.term.selection = None;
        }
        self.selected_all = false;
    }
}
#[test]
fn win32_input_negotiation_is_local_to_each_screen() {
    let mut s = Screen::new(Size(80, 10), 0, String::new());
    let other = Screen::new(Size(80, 10), 0, String::new());
    for bytes in [
        b"\x1b]2;\x1b[?9001h\x07".as_slice(),
        b"\x1bP\x1b[?9001h\x1b\\",
        b"\x1b[?9001\x18h",
        b"\x1b[?19001h",
        b"\x1b[9001h",
        b"\x1b[?9001",
    ] {
        s.feed(bytes);
        assert!(!s.win32_input());
    }
    for &byte in b"\x1b[?9001;67;1004h" {
        s.feed(&[byte]);
    }
    s.events.0.borrow_mut().take();
    assert!(s.win32_input() && s.backarrow());
    assert!(!other.win32_input());
    s.feed(b"\x1b[?9001l");
    assert!(!s.win32_input() && s.backarrow());
    s.feed(b"\x1b[?9001h");
    assert!(s.win32_input());
    s.feed(b"\x1bc");
    assert!(!s.win32_input());
}

#[test]
fn win32_mode_reports_and_reset_survive_chunk_boundaries() {
    let mut s = Screen::new(Size(80, 10), 0, String::new());
    let data = b"\x1b[?9001$p\x1b[?9001h\x1b[?9001$p\x1b[?9001l\x1b[?9001h";
    for split in 0..=data.len() {
        s.feed(&data[..split]);
        s.feed(&data[split..]);
        let events = s.events.0.borrow_mut().take();
        assert_eq!(
            events.reply,
            if cfg!(windows) {
                "\x1b[?9001;2$y\x1b[?9001;1$y"
            } else {
                "\x1b[?9001;0$y\x1b[?9001;0$y"
            }
        );
        assert!(events.win32_input_ended && s.win32_input());
        s.feed(b"\x1b[?9001h");
        assert!(!s.events.0.borrow_mut().take().win32_input_ended);
        s.feed(b"\x1bc");
        assert!(s.events.0.borrow_mut().take().win32_input_ended);
        assert!(!s.win32_input());
    }
}

#[test]
fn vt_keyboard_modes_are_local_and_reported_in_order() {
    use alacritty_terminal::term::TermMode;
    let mut first = Screen::new(Size(80, 10), 0, String::new());
    let second = Screen::new(Size(80, 10), 0, String::new());
    let bytes = b"\x1b[?67$p\x1b[?1;067;2004h\x1b[20h\x1b[?67$p\x1b[20$p";
    for split in 0..=bytes.len() {
        first.feed(&bytes[..split]);
        first.feed(&bytes[split..]);
        let events = first.events.0.borrow_mut().take();
        assert_eq!(events.reply, "\x1b[?67;2$y\x1b[?67;1$y\x1b[20;1$y");
        assert!(first.backarrow());
        assert!(first.term.mode().contains(
            TermMode::APP_CURSOR | TermMode::BRACKETED_PASTE | TermMode::LINE_FEED_NEW_LINE
        ));
        assert!(!second.backarrow());
        assert!(!second.term.mode().contains(TermMode::LINE_FEED_NEW_LINE));
        first.feed(b"\x1b[?67;1l\x1b[20l");
        assert!(!first.backarrow());
        assert!(
            !first
                .term
                .mode()
                .intersects(TermMode::APP_CURSOR | TermMode::LINE_FEED_NEW_LINE)
        );
    }
    first.feed(b"\x1b[?67h\x1b[20h\x1bc");
    assert!(!first.backarrow());
    assert!(!first.term.mode().contains(TermMode::LINE_FEED_NEW_LINE));
}

#[test]
fn vt_keyboard_modes_ignore_incomplete_or_unrelated_sequences() {
    let mut s = Screen::new(Size(80, 10), 0, String::new());
    for bytes in [
        b"\x1b[67h".as_slice(),
        b"\x1b[?167h",
        b"\x1b[?67:1h",
        b"\x1b[?67\x18h",
        b"\x1b[?67\x1ah",
        b"\x1b[?67\x1b[1h",
        b"\x1b[?67m",
        b"\x1b]2;\x1b[?67h\x07",
        b"\x1bP\x1b[?67h\x1b\\",
    ] {
        s.feed(bytes);
        assert!(!s.backarrow(), "{bytes:?}");
    }
    s.feed(b"\x1b[?");
    s.feed(&[b'9'; 8192]);
    s.feed(b"h");
    assert!(!s.backarrow());
    s.feed(b"\x1b[?67h");
    assert!(s.backarrow());
}

#[test]
fn wraps_and_limits() {
    use alacritty_terminal::index::{Column, Line};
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
            assert_eq!(s.control_high, 2 * MIB);
            s.feed(b"\x1b");
            s.feed(b"\\z");
        }
        assert_eq!(s.term.grid()[Line(4)][Column(1)].c, 'z');
    }
}
#[test]
fn sequence_watermark_survives_termination_and_cancellation() {
    let mut s = Screen::new(Size(80, 10), 100, String::new());
    s.feed(b"\x1bPdiscard\x1b\\");
    assert_eq!(s.control_high, 0);
    s.feed(b"\x1b]2;abc\x07");
    assert_eq!(s.control_high, 5);
    s.feed(b"\x1b]2;abcdef\x18\x1b]2;a\x07");
    assert_eq!(s.control_high, 8);
}
#[derive(Default)]
pub struct Links {
    items: std::collections::VecDeque<(u64, String)>,
    counter: u64,
    pub bytes: usize,
    pub high: usize,
    pub high_entries: usize,
    pub evicted: usize,
}
impl Links {
    fn insert(&mut self, uri: String) -> String {
        while self.items.len() >= 256 || self.bytes + uri.len() > MIB {
            if let Some((_, old)) = self.items.pop_front() {
                self.bytes -= old.len();
                self.evicted += 1
            } else {
                break;
            }
        }
        self.counter += 1;
        self.bytes += uri.len();
        self.high = self.high.max(self.bytes);
        self.items.push_back((self.counter, uri));
        self.high_entries = self.high_entries.max(self.items.len());
        self.counter.to_string()
    }
    pub fn get(&self, key: &str) -> Option<&str> {
        let n = key.parse::<u64>().ok()?;
        self.items
            .iter()
            .find(|(id, _)| *id == n)
            .map(|(_, s)| s.as_str())
    }
}
#[test]
fn link_eviction() {
    let mut links = Links::default();
    for _ in 0..257 {
        links.insert("https://a.example".into());
    }
    assert!(links.get("1").is_none());
    assert_eq!(links.evicted, 1);
    assert_eq!(links.high_entries, 256);
}
