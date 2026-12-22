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

// Winit's text includes the layout and Shift. Only fall back to the physical
// key for events without text, never for composed or non-ASCII input.
fn control_byte(key: &str, text: &str) -> Option<u8> {
    let byte = match text.as_bytes() {
        [ch] => *ch,
        [] => match key.as_bytes() {
            b"space" => b' ',
            b"slash" => b'/',
            [ch] if ch.is_ascii_alphabetic() => *ch,
            _ => return None,
        },
        _ => return None,
    };
    Some(match byte {
        b'a'..=b'z' | b'A'..=b'Z' => byte & 31,
        b' ' | b'2' | b'@' | b'`' => 0,
        b'3' | b'[' | b'{' => 0x1b,
        b'4' | b'\\' | b'|' => 0x1c,
        b'5' | b']' | b'}' => 0x1d,
        b'6' | b'^' | b'~' => 0x1e,
        b'7' | b'_' => 0x1f,
        b'/' if key != "numpaddivide" => 0x1f,
        b'8' => 0x7f,
        _ => return None,
    })
}

pub fn encode_key(k: &str, text: &str, m: Mods, mode: TermMode, backarrow: bool) -> String {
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
    // With Num Lock off, reuse the navigation keys' modifier and cursor modes.
    let k = if text.is_empty() {
        match k {
            "numpad0" => "insert",
            "numpad1" => "end",
            "numpad2" => "down",
            "numpad3" => "pagedown",
            "numpad4" => "left",
            "numpad6" => "right",
            "numpad7" => "home",
            "numpad8" => "up",
            "numpad9" => "pageup",
            "numpaddecimal" => "delete",
            _ => k,
        }
    } else {
        k
    };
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
    let text = match k {
        "escape" => "\x1b",
        "tab" if m.shift_key() => "\x1b[Z",
        "tab" => "\t",
        "enter" | "numpadenter" if mode.contains(TermMode::LINE_FEED_NEW_LINE) => "\r\n",
        "enter" | "numpadenter" => "\r",
        "backspace" if m.control_key() != backarrow => "\x08",
        "backspace" => "\x7f",
        _ => text,
    };
    let mut out = if m.control_key()
        && let Some(byte) = control_byte(k, text)
    {
        String::from(char::from(byte))
    } else {
        text.to_owned()
    };
    if m.alt_key() && !out.is_empty() {
        out.insert(0, '\x1b')
    }
    out
}
#[cfg(test)]
fn encode(k: &str, text: &str, m: Mods, mode: TermMode) -> String {
    encode_key(k, text, m, mode, false)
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
fn legacy_ctrl_printable_ascii() {
    // Check both levels of a US keyboard, including punctuation that stays printable.
    let check = |key: &str, plain: char, shifted: char, ctrl: u8, ctrl_shift: u8| {
        for (shift, ch, byte) in [
            (Mods::empty(), plain, ctrl),
            (Mods::SHIFT, shifted, ctrl_shift),
        ] {
            let text = ch.to_string();
            for (alt, prefix) in [(Mods::empty(), ""), (Mods::ALT, "\x1b")] {
                let mods = shift | alt;
                let mode = TermMode::empty();
                assert_eq!(encode(key, &text, mods, mode), format!("{prefix}{ch}"));
                assert_eq!(
                    encode(key, &text, mods | Mods::CONTROL, mode),
                    format!("{prefix}{}", char::from(byte)),
                    "Ctrl with {ch:?} on {key}"
                );
            }
        }
    };
    for (byte, ch) in (1..=26).zip('a'..='z') {
        check(&ch.to_string(), ch, ch.to_ascii_uppercase(), byte, byte);
    }
    for (key, plain, shifted, ctrl, ctrl_shift) in [
        ("0", '0', ')', b'0', b')'),
        ("1", '1', '!', b'1', b'!'),
        ("2", '2', '@', 0, 0),
        ("3", '3', '#', 27, b'#'),
        ("4", '4', '$', 28, b'$'),
        ("5", '5', '%', 29, b'%'),
        ("6", '6', '^', 30, 30),
        ("7", '7', '&', 31, b'&'),
        ("8", '8', '*', 127, b'*'),
        ("9", '9', '(', b'9', b'('),
        ("space", ' ', ' ', 0, 0),
        ("backquote", '`', '~', 0, 30),
        ("minus", '-', '_', b'-', 31),
        ("equal", '=', '+', b'=', b'+'),
        ("bracketleft", '[', '{', 27, 27),
        ("bracketright", ']', '}', 29, 29),
        ("backslash", '\\', '|', 28, 28),
        ("semicolon", ';', ':', b';', b':'),
        ("quote", '\'', '"', b'\'', b'"'),
        ("comma", ',', '<', b',', b'<'),
        ("period", '.', '>', b'.', b'>'),
        ("slash", '/', '?', 31, b'?'),
    ] {
        check(key, plain, shifted, ctrl, ctrl_shift);
    }
}

#[test]
fn legacy_ctrl_follows_layout_text() {
    for (key, text, mods, expected) in [
        ("q", "a", Mods::CONTROL, "\x01"),
        ("y", "Z", Mods::CONTROL, "\x1a"),
        ("m", ",", Mods::CONTROL, ","),
        ("7", "/", Mods::CONTROL | Mods::SHIFT, "\x1f"),
        ("2", "é", Mods::CONTROL, "é"),
        ("q", "й", Mods::CONTROL, "й"),
        ("a", "a\u{301}", Mods::CONTROL, "a\u{301}"),
        ("q", "@", Mods::empty(), "@"), // AltGr on a German layout
        ("c", "", Mods::CONTROL, "\x03"),
        ("space", "", Mods::CONTROL, "\0"),
        ("backspace", "", Mods::CONTROL, "\x08"),
        ("backspace", "", Mods::empty(), "\x7f"),
        ("tab", "", Mods::CONTROL | Mods::SHIFT, "\x1b[Z"),
        ("enter", "", Mods::CONTROL, "\r"),
        ("escape", "", Mods::CONTROL, "\x1b"),
    ] {
        for (alt, prefix) in [(Mods::empty(), ""), (Mods::ALT, "\x1b")] {
            assert_eq!(
                encode(key, text, mods | alt, TermMode::empty()),
                format!("{prefix}{expected}"),
                "{key} with {text:?}"
            );
        }
    }
}

#[test]
fn legacy_ctrl_keypad_navigation_and_operators() {
    for mods in [
        Mods::empty(),
        Mods::CONTROL,
        Mods::SHIFT | Mods::CONTROL,
        Mods::ALT | Mods::CONTROL,
    ] {
        for (key, nav, ss3) in [
            ("numpad0", "insert", "p"),
            ("numpad1", "end", "q"),
            ("numpad2", "down", "r"),
            ("numpad3", "pagedown", "s"),
            ("numpad4", "left", "t"),
            ("numpad6", "right", "v"),
            ("numpad7", "home", "w"),
            ("numpad8", "up", "x"),
            ("numpad9", "pageup", "y"),
            ("numpaddecimal", "delete", "n"),
        ] {
            for mode in [TermMode::empty(), TermMode::APP_CURSOR] {
                assert_eq!(encode(key, "", mods, mode), encode(nav, "", mods, mode));
            }
            assert_eq!(
                encode(key, "", mods, TermMode::APP_KEYPAD),
                format!("\x1bO{ss3}")
            );
        }
        assert_eq!(encode("numpad5", "", mods, TermMode::empty()), "");
        assert_eq!(encode("numpad5", "", mods, TermMode::APP_KEYPAD), "\x1bOu");
        for (key, text, ss3) in [
            ("numpaddivide", "/", "o"),
            ("numpadmultiply", "*", "j"),
            ("numpadadd", "+", "k"),
            ("numpadsubtract", "-", "m"),
            ("numpaddecimal", ".", "n"),
        ] {
            let prefix = if mods.alt_key() { "\x1b" } else { "" };
            assert_eq!(
                encode(key, text, mods, TermMode::empty()),
                format!("{prefix}{text}")
            );
            assert_eq!(
                encode(key, text, mods, TermMode::APP_KEYPAD),
                format!("\x1bO{ss3}")
            );
        }
    }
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
            for mods in [
                Mods::empty(),
                Mods::CONTROL,
                Mods::ALT,
                Mods::CONTROL | Mods::ALT,
            ] {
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
