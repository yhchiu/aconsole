use alacritty_terminal::term::TermMode;
use winit::keyboard::{ModifiersState as Mods, PhysicalKey};
pub fn name(key: PhysicalKey) -> String {
    let PhysicalKey::Code(code) = key else {
        return String::new();
    };
    let code = format!("{code:?}").to_lowercase();
    for p in ["key", "digit", "arrow"] {
        if let Some(k) = code.strip_prefix(p) {
            return k.into();
        }
    }
    code
}
pub fn chord(k: &str, m: Mods) -> String {
    format!(
        "{}{}{}{k}",
        if m.alt_key() { "alt+" } else { "" },
        if m.control_key() { "ctrl+" } else { "" },
        if m.shift_key() { "shift+" } else { "" }
    )
}
/// The action that plain Ctrl+C or Ctrl+V asks for when `clipboard.ctrl_copy_paste` is on.
pub fn ctrl_copy_paste(k: &str, m: Mods) -> Option<&'static str> {
    if m.control_key() && !m.shift_key() && !m.alt_key() && !m.super_key() {
        match k {
            "c" => Some("copy"),
            "v" => Some("paste"),
            _ => None,
        }
    } else {
        None
    }
}
pub fn encode(k: &str, text: &str, m: Mods, mode: TermMode) -> String {
    let modifier = 1 + m.shift_key() as u8 + 2 * m.alt_key() as u8 + 4 * m.control_key() as u8;
    // Screen and tmux expect literal digits after their prefixes. Less
    // needs a normal Return when terminfo has no keypad Enter (kent).
    if mode.contains(TermMode::APP_KEYPAD)
        && let Some(n) = k.strip_prefix("numpad")
        && n != "enter"
        && !matches!(text.as_bytes(), [b'0'..=b'9'])
    {
        let ch = match n {
            "add" => 'k',
            "subtract" => 'm',
            "divide" => 'o',
            "multiply" => 'j',
            "decimal" => 'n',
            n if n.len() == 1 && n.as_bytes()[0].is_ascii_digit() => {
                (b'p' + n.as_bytes()[0] - b'0') as char
            }
            _ => return text.into(),
        };
        return format!("\x1bO{ch}");
    }
    if let Some(i) = [
        "up", "down", "right", "left", "home", "end", "f1", "f2", "f3", "f4",
    ]
    .iter()
    .position(|&s| s == k)
    {
        let c = b"ABCDHFPQRS"[i] as char;
        return if modifier > 1 {
            format!("\x1b[1;{modifier}{c}")
        } else if i >= 6 || mode.contains(TermMode::APP_CURSOR) {
            format!("\x1bO{c}")
        } else {
            format!("\x1b[{c}")
        };
    }
    if let Some(i) = [
        "insert", "delete", "pageup", "pagedown", "f5", "f6", "f7", "f8", "f9", "f10", "f11", "f12",
    ]
    .iter()
    .position(|&s| s == k)
    {
        let n = [2, 3, 5, 6, 15, 17, 18, 19, 20, 21, 23, 24][i];
        return if modifier == 1 {
            format!("\x1b[{n}~")
        } else {
            format!("\x1b[{n};{modifier}~")
        };
    }
    let mut out = match k {
        "escape" => "\x1b",
        "tab" if m.shift_key() => "\x1b[Z",
        "tab" => "\t",
        "enter" | "numpadenter" => "\r",
        "backspace" => "\x7f",
        "space" if m.control_key() => "\0",
        // Ctrl+/ shares Ctrl+_'s byte. Other layouts can put a different character here.
        "slash" if m.control_key() && matches!(text, "/" | "") => "\x1f",
        _ => text,
    }
    .to_owned();
    if m.control_key() && k.len() == 1 && k.as_bytes()[0].is_ascii_alphabetic() {
        out = ((k.as_bytes()[0] & 31) as char).into()
    }
    if m.alt_key() && !out.is_empty() {
        out.insert(0, '\x1b')
    }
    out
}
#[test]
fn modes() {
    assert_eq!(
        name(PhysicalKey::Code(winit::keyboard::KeyCode::Digit1)),
        "1"
    );
    assert_eq!(
        encode("left", "", Mods::SHIFT, TermMode::empty()),
        "\x1b[1;2D"
    );
    assert_eq!(
        encode("up", "", Mods::empty(), TermMode::APP_CURSOR),
        "\x1bOA"
    );
    assert_eq!(encode("c", "c", Mods::CONTROL, TermMode::empty()), "\x03");
    assert_eq!(ctrl_copy_paste("c", Mods::CONTROL), Some("copy"));
    assert_eq!(ctrl_copy_paste("v", Mods::CONTROL), Some("paste"));
    assert_eq!(ctrl_copy_paste("c", Mods::CONTROL | Mods::SHIFT), None);
    assert_eq!(ctrl_copy_paste("c", Mods::CONTROL | Mods::ALT), None);
    assert_eq!(ctrl_copy_paste("x", Mods::CONTROL), None);
}

#[test]
fn ctrl_slash_sends_unit_separator() {
    let mode = TermMode::empty();
    for text in ["/", ""] {
        assert_eq!(encode("slash", text, Mods::CONTROL, mode), "\x1f");
    }
    assert_eq!(encode("slash", "/", Mods::empty(), mode), "/");
    assert_eq!(encode("slash", "?", Mods::SHIFT, mode), "?");
    assert_eq!(encode("slash", "-", Mods::CONTROL, mode), "-");
    assert_eq!(
        encode("numpaddivide", "/", Mods::CONTROL, TermMode::APP_KEYPAD),
        "\x1bOo"
    );
}

#[test]
fn numpad_enter_matches_return_in_both_keypad_modes() {
    for mode in [TermMode::empty(), TermMode::APP_KEYPAD] {
        for text in ["", "\r"] {
            for mods in [Mods::empty(), Mods::SHIFT, Mods::CONTROL, Mods::ALT] {
                assert_eq!(
                    encode("numpadenter", text, mods, mode),
                    encode("enter", text, mods, mode)
                );
            }
        }
    }
}

#[test]
fn numpad_digits_match_the_number_row_when_num_lock_produces_text() {
    for digit in '0'..='9' {
        let key = format!("numpad{digit}");
        let text = digit.to_string();
        for mode in [TermMode::empty(), TermMode::APP_KEYPAD] {
            for mods in [Mods::empty(), Mods::CONTROL, Mods::ALT] {
                assert_eq!(
                    encode(&key, &text, mods, mode),
                    encode(&text, &text, mods, mode)
                );
            }
        }
    }
}

pub fn mouse(code: u8, x: u32, y: u32, released: bool, sgr: bool) -> Vec<u8> {
    if sgr {
        format!("\x1b[<{code};{x};{y}{}", if released { 'm' } else { 'M' }).into_bytes()
    } else if x < 224 && y < 224 {
        vec![
            27,
            91,
            77,
            32 + if released { 3 } else { code },
            32 + x as u8,
            32 + y as u8,
        ]
    } else {
        vec![]
    }
}
#[test]
fn release() {
    assert_eq!(mouse(2, 1, 7, true, true), b"\x1b[<2;1;7m");
}
pub fn zoom(mode: TermMode, m: Mods) -> bool {
    m.control_key() && (!mode.intersects(TermMode::MOUSE_MODE) || m.shift_key())
}
#[test]
fn wheel() {
    assert!(zoom(TermMode::empty(), Mods::CONTROL));
    assert!(!zoom(TermMode::MOUSE_DRAG, Mods::CONTROL));
    assert!(zoom(TermMode::MOUSE_DRAG, Mods::CONTROL | Mods::SHIFT));
    assert!(!zoom(TermMode::empty(), Mods::SHIFT));
}
pub fn commit_allowed(owner: Option<u64>, active: u64, focused: bool) -> bool {
    focused && owner.is_none_or(|id| id == active)
}
#[test]
fn ime_session() {
    assert!(commit_allowed(Some(1), 1, true));
    assert!(!commit_allowed(Some(1), 2, true));
    assert!(!commit_allowed(None, 1, false));
}

#[derive(Default)]
pub struct Held(Vec<PhysicalKey>);
impl Held {
    pub fn accept(&mut self, key: PhysicalKey, down: bool, repeat: bool) -> bool {
        if !down {
            self.0.retain(|&held| held != key);
            return true;
        }
        let held = self.0.contains(&key);
        if repeat {
            return held;
        }
        if !held {
            self.0.push(key);
        }
        true
    }
    pub fn clear(&mut self) {
        self.0.clear();
    }
}

#[test]
fn repeats_require_a_new_press_after_reset() {
    let mut held = Held::default();
    let key = PhysicalKey::Code(winit::keyboard::KeyCode::KeyC);
    assert!(held.accept(key, true, false));
    assert!(held.accept(key, true, true));
    held.clear();
    assert!(!held.accept(key, true, true));
    assert!(held.accept(key, true, false));
    assert!(held.accept(key, false, false));
    assert!(!held.accept(key, true, true));
}
