//! Encode a complete stroke for a particular terminal, bypassing UI bindings.
use super::*;
use aconsole::{snippets::sequence::Stroke, terminal::Screen};

pub fn encode(stroke: Stroke, screen: &Screen) -> String {
    #[cfg(any(windows, test))]
    if screen.win32_input() {
        return native_pair(stroke);
    }
    let name = match stroke.name() {
        "Esc" => "escape".into(),
        name => name.to_ascii_lowercase(),
    };
    let mut buf = [0; 4];
    let text = stroke.character().map_or("", |c| &*c.encode_utf8(&mut buf));
    encode_key(
        &name,
        text,
        stroke.mods(),
        *screen.term.mode(),
        screen.backarrow(),
        &Key::Unidentified(NativeKey::Unidentified),
        || None,
    )
}

#[cfg(any(windows, test))]
fn native_pair(stroke: Stroke) -> String {
    // A snippet has no window message. Use the layout to resolve the scan
    // code, and only the modifiers that belong to this particular chord.
    let vk = match stroke.name() {
        "Backspace" => 8,
        "Tab" => 9,
        "Enter" => 13,
        "Esc" => 27,
        "PageUp" => 33,
        "PageDown" => 34,
        "End" => 35,
        "Home" => 36,
        "Left" => 37,
        "Up" => 38,
        "Right" => 39,
        "Down" => 40,
        "Insert" => 45,
        "Delete" => 46,
        name if name.starts_with('F') => 111 + name[1..].parse::<u16>().unwrap(),
        _ => u16::from(stroke.letter().unwrap().to_ascii_uppercase()),
    };
    let mods = stroke.mods();
    let flags = (u16::from(mods.control_key()) * 8)
        | (u16::from(mods.shift_key()) * 16)
        | (u16::from(mods.alt_key()) * 2);
    let key = win32::Key::from_message(vk, scan(vk), flags);
    let unit = if !mods.control_key()
        && let Some(c) = stroke.character()
    {
        c as u16
    } else {
        key.fallback_unit()
    };
    let mut out = String::with_capacity(64);
    key.write(&mut out, true, unit, 1);
    key.write(&mut out, false, unit, 1);
    out
}
#[cfg(windows)]
fn scan(vk: u16) -> u32 {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{MAPVK_VK_TO_VSC_EX, MapVirtualKeyW};
    // SAFETY: pure conversion of a supported VK, with no pointers.
    let scan = unsafe { MapVirtualKeyW(vk.into(), MAPVK_VK_TO_VSC_EX) };
    win32::native::scan_bits(scan)
}
#[cfg(all(test, not(windows)))]
fn scan(vk: u16) -> u32 {
    // Representative US scan codes for the platform-independent record tests.
    match vk {
        67 => 46 << 16,
        38 => 0x148 << 16,
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aconsole::{
        Size,
        snippets::sequence::{NAMES, Sequence},
    };
    #[test]
    fn per_session_vt_modes_and_local_modifier_state() {
        let mut screen = Screen::new(Size(120, 40), 0, String::new());
        let keys = Sequence::parse(
            "{Esc}{Ctrl+C}{Ctrl+D}{Alt+B}{Shift+Tab}{Up}{Backspace}{Enter}{Ctrl+Left}".into(),
            true,
        )
        .unwrap()
        .keys;
        let all = |s: &Screen| keys.iter().map(|k| encode(*k, s)).collect::<String>();
        assert_eq!(all(&screen), "\x1b\x03\x04\x1bb\x1b[Z\x1b[A\x7f\r\x1b[1;5D");
        screen.feed(b"\x1b[?1h\x1b[?67h\x1b[20h");
        assert_eq!(
            all(&screen),
            "\x1b\x03\x04\x1bb\x1b[Z\x1bOA\x08\r\n\x1b[1;5D"
        );
        for name in NAMES {
            let k = Sequence::parse(format!("{{{name}}}"), true).unwrap().keys[0];
            assert!(!encode(k, &screen).is_empty());
            assert_eq!(native_pair(k).matches('_').count(), 2);
        }
    }
    #[test]
    fn win32_pair_is_self_contained_and_stops_when_mode_ends() {
        let mut screen = Screen::new(Size(120, 40), 0, String::new());
        let keys = Sequence::parse("{Ctrl+C}{Up}".into(), true).unwrap().keys;
        screen.feed(b"\x1b[?9001h");
        let down = encode(keys[0], &screen);
        assert!(down.contains(";3;1;8;1_") && down.contains(";3;0;8;1_"));
        #[cfg(not(windows))]
        assert_eq!(
            encode(keys[1], &screen),
            "\x1b[38;72;0;1;256;1_\x1b[38;72;0;0;256;1_"
        );
        screen.feed(b"\x1b[?9001l");
        assert_eq!(encode(keys[0], &screen), "\x03");
    }
}
