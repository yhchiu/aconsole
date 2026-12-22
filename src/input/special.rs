use super::*;

fn modifiers() -> [Mods; 8] {
    let (s, a, c) = (Mods::SHIFT, Mods::ALT, Mods::CONTROL);
    [Mods::empty(), s, a, s | a, c, c | s, c | a, c | a | s]
}

#[test]
fn special_keys_in_both_cursor_modes() {
    for mode in [TermMode::empty(), TermMode::APP_CURSOR] {
        for (n, m) in (1..=8).zip(modifiers()) {
            for (key, ch) in [
                ("up", 'A'),
                ("down", 'B'),
                ("right", 'C'),
                ("left", 'D'),
                ("home", 'H'),
                ("end", 'F'),
                ("f1", 'P'),
                ("f2", 'Q'),
                ("f3", 'R'),
                ("f4", 'S'),
            ] {
                let expected = if n > 1 {
                    format!("\x1b[1;{n}{ch}")
                } else if key.starts_with('f') || !mode.is_empty() {
                    format!("\x1bO{ch}")
                } else {
                    format!("\x1b[{ch}")
                };
                assert_eq!(encode(key, "", m, mode), expected, "{key} {m:?}");
            }
            for (key, code) in [
                ("insert", 2),
                ("delete", 3),
                ("pageup", 5),
                ("pagedown", 6),
                ("f5", 15),
                ("f6", 17),
                ("f7", 18),
                ("f8", 19),
                ("f9", 20),
                ("f10", 21),
                ("f11", 23),
                ("f12", 24),
            ] {
                let suffix = if n == 1 {
                    String::new()
                } else {
                    format!(";{n}")
                };
                assert_eq!(
                    encode(key, "", m, mode),
                    format!("\x1b[{code}{suffix}~"),
                    "{key} {m:?}"
                );
            }
            let prefix = if m.alt_key() { "\x1b" } else { "" };
            for (key, bytes) in [
                ("escape", "\x1b"),
                ("enter", "\r"),
                ("tab", if m.shift_key() { "\x1b[Z" } else { "\t" }),
                ("backspace", if m.control_key() { "\x08" } else { "\x7f" }),
            ] {
                assert_eq!(
                    encode(key, "", m, mode),
                    format!("{prefix}{bytes}"),
                    "{key} {m:?}"
                );
            }
        }
    }
}

#[test]
fn higher_function_keys_follow_the_keysym() {
    use NamedKey::*;
    for (key, code) in [
        (F13, 25),
        (F14, 26),
        (F15, 28),
        (F16, 29),
        (F17, 31),
        (F18, 32),
        (F19, 33),
        (F20, 34),
        (F21, 42),
        (F22, 43),
        (F23, 44),
        (F24, 45),
    ] {
        for (n, m) in (1..=8).zip(modifiers()) {
            let suffix = if n == 1 {
                String::new()
            } else {
                format!(";{n}")
            };
            let k = format!("{key:?}").to_lowercase();
            assert_eq!(
                encode_key(
                    &k,
                    "",
                    m,
                    TermMode::empty(),
                    false,
                    &Key::Named(key),
                    || None
                ),
                format!("\x1b[{code}{suffix}~")
            );
        }
    }
    // Some layouts use the F13 scan code for a desktop key.
    assert_eq!(
        encode_key(
            "f13",
            "",
            Mods::empty(),
            TermMode::empty(),
            false,
            &Key::Named(AudioVolumeUp),
            || None,
        ),
        ""
    );
}

#[test]
fn keypad_navigation_follows_num_lock_and_shift() {
    use NamedKey::*;
    for keypad in [TermMode::empty(), TermMode::APP_KEYPAD] {
        for cursor in [TermMode::empty(), TermMode::APP_CURSOR] {
            let mode = keypad | cursor;
            for (n, m) in (1..=8).zip(modifiers()) {
                for (physical, logical, nav) in [
                    ("numpad0", Insert, "insert"),
                    ("numpad1", End, "end"),
                    ("numpad2", ArrowDown, "down"),
                    ("numpad3", PageDown, "pagedown"),
                    ("numpad4", ArrowLeft, "left"),
                    ("numpad6", ArrowRight, "right"),
                    ("numpad7", Home, "home"),
                    ("numpad8", ArrowUp, "up"),
                    ("numpad9", PageUp, "pageup"),
                    ("numpaddecimal", Delete, "delete"),
                ] {
                    assert_eq!(
                        encode_key(physical, "", m, mode, false, &Key::Named(logical), || None),
                        encode(nav, "", m, mode),
                        "{physical} {m:?} {mode:?}"
                    );
                }
                for logical in [Key::Named(Clear), Key::Unidentified(NativeKey::Xkb(0xff9d))] {
                    let expected = if n > 1 {
                        format!("\x1b[1;{n}E")
                    } else if cursor.is_empty() {
                        "\x1b[E".into()
                    } else {
                        "\x1bOE".into()
                    };
                    assert_eq!(
                        encode_key("numpad5", "", m, mode, false, &logical, || None),
                        expected
                    );
                }
                for decimal in [".", ","] {
                    assert_eq!(
                        encode_key(
                            "numpaddecimal",
                            decimal,
                            m,
                            mode,
                            false,
                            &Key::Character(decimal.into()),
                            || None,
                        ),
                        encode("period", decimal, m, mode)
                    );
                }
            }
        }
    }
}

#[test]
fn application_operators_follow_num_lock_and_modifiers() {
    for (key, text, suffix) in [
        ("numpadadd", "+", 'k'),
        ("numpadsubtract", "-", 'm'),
        ("numpadmultiply", "*", 'j'),
        ("numpaddivide", "/", 'o'),
    ] {
        for (mods, parameter) in modifiers()
            .into_iter()
            .zip(["", "2", "3", "4", "5", "6", "7", "8"])
        {
            for cursor in [TermMode::empty(), TermMode::APP_CURSOR] {
                let app = cursor | TermMode::APP_KEYPAD;
                let logical = Key::Character(text.into());
                let send = |lock| encode_key(key, text, mods, app, false, &logical, || lock);
                assert_eq!(send(Some(true)), text, "{key} {mods:?}");
                assert_eq!(
                    send(Some(false)),
                    format!("\x1bO{parameter}{suffix}"),
                    "{key} {mods:?}"
                );
                assert_eq!(send(None), format!("\x1bO{suffix}"));
                let prefix = if mods.alt_key() { "\x1b" } else { "" };
                assert_eq!(
                    encode_key(key, text, mods, cursor, false, &logical, || panic!(
                        "normal keypad"
                    )),
                    format!("{prefix}{text}")
                );
            }
        }
    }
}

#[test]
fn only_application_operators_need_lock_state() {
    let app = TermMode::APP_KEYPAD;
    for (k, text, expected) in [
        ("slash", "/", "\x1f"),
        ("numpad2", "2", "\0"),
        ("numpad2", "", "\x1bOr"),
        ("numpadenter", "\r", "\r"),
        ("numpaddecimal", "", "\x1bOn"),
    ] {
        assert_eq!(
            encode_key(
                k,
                text,
                Mods::CONTROL,
                app,
                false,
                &Key::Unidentified(NativeKey::Unidentified),
                || panic!("unnecessary lookup for {k}")
            ),
            expected
        );
    }
}
