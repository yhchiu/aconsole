//! ConPTY's Win32 input mode serializes one KEY_EVENT_RECORD per CSI.
use aconsole::{pipe::Pipe, terminal::MIB};
use std::fmt::Write;
use winit::keyboard::PhysicalKey;

#[cfg(windows)]
pub mod native;

const ENHANCED: u16 = 0x100;
const LOCKS: u16 = 0xe0;
const CTRL: u16 = 0x0c;
const ALT: u16 = 0x03;
const SHIFT: u16 = 0x10;
const MAX_HELD: usize = 256;
// Even with five-digit fields, a release is at most 30 bytes.
const RELEASE_BYTES: usize = 32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Key {
    pub vk: u16,
    pub scan: u16,
    pub flags: u16,
}

impl Key {
    // A record holds one UTF-16 code unit. A non-text key still has a record.
    pub(super) fn write(self, output: &mut String, down: bool, unit: u16, repeat: u16) {
        let Self { vk, scan, flags } = self;
        let pressed = u8::from(down);
        let count = if down { repeat.max(1) } else { 1 };
        write!(output, "\x1b[{vk};{scan};{unit};{pressed};{flags};{count}_").unwrap();
    }
}

#[derive(Clone, Copy)]
pub struct Event<'a> {
    pub physical: PhysicalKey,
    pub key: Key,
    pub down: bool,
    pub repeat: bool,
    pub count: u16,
    pub text: Option<&'a str>,
}

impl Event<'_> {
    pub fn is_modifier(&self) -> bool {
        matches!(self.key.vk, 0x10..=0x12 | 0x5b | 0x5c | 0xa0..=0xa5)
    }
}

impl Key {
    // WM_KEYDOWN and WM_SYSKEYDOWN supply the layout's virtual key, not
    // necessarily the letter printed on the physical key. Bit 24 is E0.
    pub fn from_message(vk: u16, lparam: u32, flags: u16) -> Self {
        Self {
            vk,
            scan: ((lparam >> 16) & 0xff) as u16,
            flags: flags | ((lparam >> 16) as u16 & ENHANCED),
        }
    }

    // TranslateMessage doesn't produce a WM_CHAR for every combination.
    // Keep zero for non-text keys, including Ctrl+/ on a US layout. Its VK
    // still distinguishes it from Ctrl+7, Ctrl+_ and the keypad divide key.
    pub(super) fn fallback_unit(self) -> u16 {
        let ctrl = self.flags & CTRL != 0 && self.flags & ALT == 0;
        match self.vk {
            0x41..=0x5a if ctrl => self.vk & 31,
            0x08 if ctrl => 127,
            0x0d if ctrl => 10,
            0x08 | 0x09 | 0x0d | 0x1b => self.vk,
            _ => 0,
        }
    }
}

// Translate the thread keyboard state to KEY_EVENT_RECORD flags. The high
// bit of a key is its pressed state and the low bit of a lock is its toggle.
fn key_state(state: &[u8; 256]) -> u16 {
    let down = |vk: usize| u16::from(state[vk] >> 7);
    let locked = |vk: usize| u16::from(state[vk] & 1);
    down(0xa5) // VK_RMENU
        | (down(0xa4) << 1) // VK_LMENU
        | (down(0xa3) << 2) // VK_RCONTROL
        | (down(0xa2) << 3) // VK_LCONTROL
        | (down(0x10) * SHIFT)
        | (locked(0x90) << 5) // VK_NUMLOCK
        | (locked(0x91) << 6) // VK_SCROLL
        | (locked(0x14) << 7) // VK_CAPITAL
}

struct Held {
    physical: PhysicalKey,
    key: Key,
    unit: u16,
}

// Each PTY owns only the presses it accepted. Local shortcuts and IME
// composition must never leave a matching release in a different session.
#[derive(Default)]
pub struct Keyboard {
    held: Vec<Held>,
    output: String,
}

impl Keyboard {
    pub fn press(&mut self, event: Event<'_>, pipe: &Pipe) -> bool {
        let existing = self.held.iter().position(|k| k.physical == event.physical);
        if existing.is_none() && event.repeat {
            return true;
        }
        if existing.is_none() && self.held.len() == MAX_HELD {
            return false;
        }
        let mut key = event.key;
        if let Some(index) = existing {
            // A lock or layout change during auto-repeat must not leave a
            // different virtual key down when the physical key is released.
            key.vk = self.held[index].key.vk;
        }
        self.output.clear();
        let text = event.text.unwrap_or_default();
        let mut units = text.encode_utf16();
        let first = units.next().unwrap_or_else(|| key.fallback_unit());
        let unit = if units.next().is_none() {
            key.write(&mut self.output, true, first, event.count);
            first
        } else {
            // Repeat a surrogate pair or dead-key sequence as a whole. There
            // is still just one physical release. Bound even malformed input
            // by the PTY budget and don't retain large scratch allocations.
            for unit in text.encode_utf16() {
                key.write(&mut self.output, true, unit, 1);
                if self.output.len() > MIB / usize::from(event.count.max(1)) {
                    self.output = String::new();
                    return false;
                }
            }
            let len = self.output.len();
            for _ in 1..event.count {
                self.output.extend_from_within(..len);
            }
            0
        };
        let count = self.held.len() + usize::from(existing.is_none());
        let accepted = pipe.push_keys(self.output.as_bytes(), count * RELEASE_BYTES);
        if self.output.capacity() > MAX_HELD * RELEASE_BYTES {
            self.output = String::new();
        }
        if !accepted {
            return false;
        }
        let pressed = Held {
            physical: event.physical,
            key,
            unit,
        };
        if let Some(index) = existing {
            self.held[index] = pressed;
        } else {
            self.held.push(pressed);
        }
        true
    }

    pub fn release(&mut self, event: Event<'_>, pipe: &Pipe) {
        let Some(index) = self.held.iter().position(|k| k.physical == event.physical) else {
            return;
        };
        let Held { mut key, unit, .. } = self.held.remove(index);
        key.flags = (key.flags & ENHANCED) | (event.key.flags & !ENHANCED);
        self.output.clear();
        key.write(&mut self.output, false, unit, 1);
        pipe.push_keys(self.output.as_bytes(), self.held.len() * RELEASE_BYTES);
    }

    // End key ownership before moving focus, changing tabs or starting a
    // paste. A disabled mode must never receive another Win32 sequence.
    pub fn reset(&mut self, pipe: Option<&Pipe>, enabled: bool) {
        if self.held.is_empty() {
            return;
        }
        self.output.clear();
        if enabled {
            for mut held in self.held.drain(..).rev() {
                held.key.flags &= ENHANCED | LOCKS;
                held.key.write(&mut self.output, false, held.unit, 1);
            }
        } else {
            self.held.clear();
        }
        if let Some(pipe) = pipe {
            pipe.push_keys(self.output.as_bytes(), 0);
        }
    }
}

#[cfg(test)]
pub fn press(code: winit::keyboard::KeyCode, vk: u16, scan: u16, flags: u16) -> Event<'static> {
    Event {
        physical: code.into(),
        key: Key::from_message(vk, u32::from(scan) << 16 | 1, flags),
        down: true,
        repeat: false,
        count: 1,
        text: None,
    }
}

#[cfg(test)]
mod tests;

#[test]
fn key_records_keep_identity_direction_and_repeat_count() {
    let mut out = String::new();
    let j = Key {
        vk: 74,
        scan: 36,
        flags: 8,
    };
    j.write(&mut out, true, 10, 1);
    assert_eq!(out, "\x1b[74;36;10;1;8;1_");
    out.clear();
    j.write(&mut out, true, 10, 7);
    j.write(&mut out, false, 10, 7);
    assert_eq!(out, "\x1b[74;36;10;1;8;7_\x1b[74;36;10;0;8;1_");
    out.clear();
    Key {
        vk: 13,
        scan: 28,
        flags: 0x110,
    }
    .write(&mut out, true, 13, 0);
    assert_eq!(out, "\x1b[13;28;13;1;272;1_");
}
