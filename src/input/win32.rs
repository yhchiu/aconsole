//! ConPTY's Win32 input mode serializes one KEY_EVENT_RECORD per CSI.
use std::fmt::Write;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Key {
    pub vk: u16,
    pub scan: u16,
    pub flags: u16,
}

impl Key {
    // A record holds one UTF-16 code unit. A non-text key still has a record.
    pub fn write(self, output: &mut String, down: bool, unit: u16, repeat: u16) {
        let Self { vk, scan, flags } = self;
        let pressed = u8::from(down);
        let count = if down { repeat.max(1) } else { 1 };
        write!(output, "\x1b[{vk};{scan};{unit};{pressed};{flags};{count}_").unwrap();
    }
}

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
