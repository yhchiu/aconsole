//! Each destination owns a cursor, never a queue of future commands.
use super::*;
use aconsole::snippets::sequence::Stroke;

const BATCH: usize = 8192;
const KEYS: usize = 64;
const TABS_PER_WAKE: usize = 16;

pub(super) struct Progress {
    keys: Rc<Vec<Stroke>>,
    pub(super) next: usize,
}

impl Paste {
    pub fn is_snippet(&self) -> bool {
        self.sequence.is_some()
    }
    fn pump_sequence(&mut self, pipe: &Pipe, screen: &Screen) -> bool {
        let state = self.sequence.as_mut().unwrap();
        let room = (MIB - Self::REPLY_LIMIT)
            .saturating_sub(pipe.stats().0)
            .min(BATCH);
        let end = self.data.len() - 2 * self.trim;
        let mut pos = self.offset;
        let mut next = state.next;
        let mut batch = Vec::new();
        while batch.len() < room && next - state.next < KEYS {
            let key = state.keys.get(next);
            let stop = key.map_or(end, |k| k.offset as usize);
            if pos < stop {
                let until = stop.min(pos + room - batch.len());
                batch.extend_from_slice(&self.data[self.trim + pos..self.trim + until]);
                pos = until;
                continue;
            }
            let Some(key) = key else { break };
            let encoded = input::snippet::encode(*key, screen);
            if encoded.len() > room - batch.len() {
                break;
            }
            batch.extend_from_slice(encoded.as_bytes());
            next += 1;
        }
        // Failed capacity checks leave both cursors unchanged. The writer
        // wakes us after a successful write, including a partial drain.
        if !batch.is_empty() && pipe.push(&batch) {
            self.offset = pos;
            state.next = next;
        }
        self.offset == end
            && state.next == state.keys.len()
            && (self.replies.is_empty() || pipe.push(&self.replies))
    }
}

impl App {
    pub fn pump_snippets(&mut self) {
        let n = self.tabs.len();
        let mut remaining = TABS_PER_WAKE;
        for off in 0..n {
            let i = (self.snippet_start + off) % n;
            let tab = &mut self.tabs[i];
            let Some(io) = &tab.io else { continue };
            let Some(p) = tab.paste.as_mut().filter(|p| p.is_snippet()) else {
                continue;
            };
            if remaining == 0 {
                self.snippet_start = i;
                break;
            }
            // Only consume the window budget when work is accepted. A
            // stalled tab must never starve destinations further down.
            let old = (p.offset, p.sequence.as_ref().unwrap().next);
            if p.pump_sequence(&io.input, &tab.screen) {
                tab.paste = None;
                remaining -= 1;
            } else if old != (p.offset, p.sequence.as_ref().unwrap().next) {
                remaining -= 1;
            }
        }
    }
    pub fn snippet_interrupted(&mut self, tabs: &[(usize, bool)]) {
        let list = tabs
            .iter()
            .map(|(i, started)| {
                let state = if *started {
                    self.lang.tr("partial", "部分送出")
                } else {
                    self.lang.tr("unsent", "未送出")
                };
                format!("{i} ({state})")
            })
            .collect::<Vec<_>>()
            .join(", ");
        self.toast_as(
            &format!(
                "{} · {list}",
                self.lang.tr("Snippet stopped", "片段傳送中斷")
            ),
            Tone::Error,
        );
    }
}

#[cfg(test)]
mod targets {
    use super::*;
    use aconsole::snippets::sequence::Sequence;
    use std::collections::BTreeSet;

    #[derive(Debug, PartialEq, Eq)]
    pub struct Targets {
        source: u64,
        pub ready: BTreeSet<u64>,
        pub skipped: BTreeSet<u64>,
    }

    impl App {
        pub fn snippet_targets(&self) -> Option<Targets> {
            let source = self.tabs.get(self.index)?;
            if !self.focused
                || !self.display_available()
                || source.io.is_none()
                || source.paste.is_some()
                || self.read.is_some()
            {
                return None;
            }
            let mut out = Targets {
                source: source.id,
                ready: BTreeSet::from([source.id]),
                skipped: BTreeSet::new(),
            };
            if self.sync_input.member(source) {
                for tab in self.tabs.iter().filter(|t| self.sync_input.member(t)) {
                    if tab.paste.is_some() {
                        out.skipped.insert(tab.id);
                    } else {
                        out.ready.insert(tab.id);
                    }
                }
            }
            Some(out)
        }

        pub fn send_snippet(
            &mut self,
            expected: &Targets,
            seq: Sequence,
            special: bool,
        ) -> Result<(), &'static str> {
            if self.snippet_targets().as_ref() != Some(expected) {
                return Err(self.lang.tr(
                    "Snippet targets changed. Select again.",
                    "接收分頁已改變，請重新選取。",
                ));
            }
            // Count a shared body only once, even if ten slow PTYs hold it.
            let mut seen = BTreeSet::new();
            let mut bytes = seq.bytes() + 12;
            for tab in &self.tabs {
                if let Some(p) = &tab.paste
                    && let Some(s) = &p.sequence
                    && seen.insert(Rc::as_ptr(&p.data))
                {
                    bytes += p.data.capacity() + s.keys.capacity() * std::mem::size_of::<Stroke>();
                }
            }
            if bytes > 17 * MIB {
                return Err(self
                    .lang
                    .tr("Pending snippets too large", "待傳送片段總量過大"));
            }
            #[cfg(any(windows, test))]
            self.release_keys();
            self.release_mouse();
            self.clear_mouse_selection();
            let keys = Rc::new(seq.keys);
            let payload = Payload::new(seq.text, !special);
            for t in self
                .tabs
                .iter_mut()
                .filter(|t| expected.ready.contains(&t.id))
            {
                let mut paste = payload.recipient(
                    !special && t.screen.term.mode().contains(TermMode::BRACKETED_PASTE),
                );
                paste.sequence = Some(Progress {
                    keys: keys.clone(),
                    next: 0,
                });
                t.paste = Some(paste);
            }
            self.pump_snippets();
            Ok(())
        }
    }
}
#[test]
fn a_full_queue_defers_a_whole_key_without_advancing_the_cursor() {
    use aconsole::snippets::sequence::Sequence;
    let screen = Screen::new(Size(80, 24), 0, String::new());
    let p = Pipe::default();
    let seq = Sequence::parse("x{Up}y{Ctrl+C}".into(), true).unwrap();
    let mut paste = Payload::new(seq.text, false).recipient(false);
    paste.sequence = Some(Progress {
        keys: Rc::new(seq.keys),
        next: 0,
    });
    let fill = MIB - Paste::REPLY_LIMIT - 3;
    assert!(p.push(&vec![0; fill]));
    assert!(!paste.pump_sequence(&p, &screen));
    assert!(!paste.pump_sequence(&p, &screen));
    paste.reply(&p, b"reply");
    assert_eq!(p.take(fill + 1)[fill..], *b"x");
    assert!(paste.pump_sequence(&p, &screen));
    assert_eq!(p.take(MIB), b"\x1b[Ay\x03reply");
    assert!(p.stats().1 <= MIB);
}
