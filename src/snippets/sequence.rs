//! Parse once before any PTY is touched. Offsets refer to the unescaped UTF-8.
use super::{BODY_LIMIT, Lang};
use winit::keyboard::ModifiersState as Mods;

pub const NAMES: &[&str] = &[
    "Enter",
    "Tab",
    "Esc",
    "Backspace",
    "Up",
    "Down",
    "Left",
    "Right",
    "Home",
    "End",
    "Insert",
    "Delete",
    "PageUp",
    "PageDown",
    "F1",
    "F2",
    "F3",
    "F4",
    "F5",
    "F6",
    "F7",
    "F8",
    "F9",
    "F10",
    "F11",
    "F12",
];
pub const MAX_KEYS: usize = 4096;
const CTRL: u8 = 1;
const ALT: u8 = 2;
const SHIFT: u8 = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stroke {
    pub offset: u32,
    code: u8,
    modifiers: u8,
}
impl Stroke {
    pub fn letter(self) -> Option<u8> {
        self.code.is_ascii_lowercase().then_some(self.code)
    }
    pub fn name(self) -> &'static str {
        if self.letter().is_some() {
            let alphabet = "abcdefghijklmnopqrstuvwxyz";
            let i = (self.code - b'a') as usize;
            &alphabet[i..i + 1]
        } else {
            NAMES[self.code as usize]
        }
    }
    pub fn mods(self) -> Mods {
        let mut m = Mods::empty();
        m.set(Mods::CONTROL, self.modifiers & CTRL != 0);
        m.set(Mods::ALT, self.modifiers & ALT != 0);
        m.set(Mods::SHIFT, self.modifiers & SHIFT != 0);
        m
    }
    pub fn character(self) -> Option<char> {
        self.letter().map(|b| {
            if self.modifiers & SHIFT != 0 {
                b.to_ascii_uppercase() as char
            } else {
                b as char
            }
        })
    }
}
#[derive(Debug)]
pub struct Sequence {
    pub text: String,
    pub keys: Vec<Stroke>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Problem {
    pub line: usize,
    pub column: usize,
    reason: LangReason,
}
type LangReason = (&'static str, &'static str);
impl Problem {
    pub fn message(&self, l: Lang) -> String {
        format!(
            "{} · {}, {}",
            l.tr(self.reason.0, self.reason.1),
            self.line,
            self.column
        )
    }
}
fn stroke(label: &str, offset: u32) -> Result<Stroke, LangReason> {
    let mut parts = label.split('+');
    let name = parts.next_back().unwrap();
    let mut modifiers = 0;
    for p in parts {
        let bit = if p.eq_ignore_ascii_case("ctrl") {
            CTRL
        } else if p.eq_ignore_ascii_case("shift") {
            SHIFT
        } else if p.eq_ignore_ascii_case("alt") {
            ALT
        } else {
            return Err(("Unknown modifier", "修飾鍵無效"));
        };
        if modifiers & bit != 0 {
            return Err(("Repeated modifier", "修飾鍵重複"));
        }
        modifiers |= bit;
    }
    let code = if modifiers != 0 && name.len() == 1 && name.as_bytes()[0].is_ascii_alphabetic() {
        name.as_bytes()[0].to_ascii_lowercase()
    } else {
        NAMES
            .iter()
            .position(|v| name.eq_ignore_ascii_case(v))
            .ok_or(("Missing or unknown key", "缺少主鍵或鍵名無效"))? as u8
    };
    Ok(Stroke {
        offset,
        code,
        modifiers,
    })
}
impl Sequence {
    pub fn parse(source: String, special: bool) -> Result<Self, Problem> {
        let error = |i: usize, reason| {
            let before = &source[..i];
            Problem {
                line: before.bytes().filter(|b| *b == b'\n').count() + 1,
                column: before.rsplit('\n').next().unwrap().chars().count() + 1,
                reason,
            }
        };
        if source.is_empty() || source.len() > BODY_LIMIT {
            return Err(error(
                0,
                ("Empty snippet or over 8 MiB", "片段空白或超過 8 MiB"),
            ));
        }
        if let Some(i) = source.find(|c: char| c.is_control() && !matches!(c, '\r' | '\n' | '\t')) {
            return Err(error(i, ("Invalid control character", "含無效控制字元")));
        }
        if !special || !source.contains(['{', '}']) {
            return Ok(Self {
                text: source,
                keys: Vec::new(),
            });
        }
        let mut text = String::with_capacity(source.len());
        let mut keys = Vec::new();
        let mut i = 0;
        while let Some(pos) = source[i..].find(['{', '}']) {
            text.push_str(&source[i..i + pos]);
            i += pos;
            let byte = source.as_bytes()[i];
            if source.as_bytes().get(i + 1) == Some(&byte) {
                text.push(char::from(byte));
                i += 2;
                continue;
            }
            let unpaired = || {
                error(
                    i,
                    (
                        "Unpaired brace. Use {{ or }} for text",
                        "大括號未配對，原文請用 {{ 或 }}",
                    ),
                )
            };
            if byte == b'}' {
                return Err(unpaired());
            }
            let end = i + 1 + source[i + 1..].find('}').ok_or_else(unpaired)?;
            if keys.len() == MAX_KEYS {
                return Err(error(i, ("Over 4,096 keys", "按鍵超過 4,096 個")));
            }
            keys.push(stroke(&source[i + 1..end], text.len() as u32).map_err(|why| error(i, why))?);
            i = end + 1;
        }
        text.push_str(&source[i..]);
        Ok(Self { text, keys })
    }
    pub fn bytes(&self) -> usize {
        self.text.capacity() + self.keys.capacity() * std::mem::size_of::<Stroke>()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn literal_and_escaped_braces_are_never_reparsed() {
        let raw = "中文{{Enter}}{Bad}\n";
        let p = Sequence::parse(raw.into(), false).unwrap();
        assert_eq!(p.text, raw);
        assert!(p.keys.is_empty());
        let s = Sequence::parse(
            "中文{{Enter}}{ESC}:wq{Enter}{ctrl+C}{Alt+B}{Shift+a}".into(),
            true,
        )
        .unwrap();
        assert_eq!(s.text, "中文{Enter}:wq");
        assert_eq!(
            s.keys.iter().map(|k| k.offset).collect::<Vec<_>>(),
            [13, 16, 16, 16, 16]
        );
        assert_eq!(s.keys[0].name(), "Esc");
        assert_eq!(s.keys[2].mods(), Mods::CONTROL);
        assert_eq!(s.keys[3].character(), Some('b'));
        assert_eq!(s.keys[4].character(), Some('A'));
    }
    #[test]
    fn validates_all_names_and_the_last_byte_before_delivery() {
        for name in NAMES {
            let label = format!("{{Ctrl+Alt+Shift+{name}}}");
            let k = Sequence::parse(label, true).unwrap().keys[0];
            assert_eq!(k.name(), *name);
            assert_eq!(k.mods(), Mods::CONTROL | Mods::ALT | Mods::SHIFT);
        }
        for s in [
            "{",
            "}",
            "{foo}",
            "{}",
            "{Ctrl}",
            "{Ctrl+}",
            "{F13}",
            "{Ctrl+ctrl+A}",
            "{Ctrl+ A}",
            "{Alt+{B}}",
            "{WaitFor}",
            "\x1b",
        ] {
            let err = Sequence::parse(format!("git status{{Enter}}\n中文字{s}"), true).unwrap_err();
            assert_eq!((err.line, err.column), (2, 4));
        }
        assert!(Sequence::parse("{Up}".repeat(MAX_KEYS), true).is_ok());
        assert!(Sequence::parse("{Up}".repeat(MAX_KEYS + 1), true).is_err());
        assert!(Sequence::parse("\0".into(), false).is_err());
    }
}
