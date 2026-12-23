use super::*;
use winit::keyboard::KeyCode::*;

fn read(pipe: &Pipe) -> String {
    String::from_utf8(pipe.take(MIB)).unwrap()
}

#[test]
fn control_chords_keep_their_original_virtual_key() {
    let pipe = Pipe::default();
    let mut keyboard = Keyboard::default();
    for (event, wire) in [
        (press(KeyJ, 74, 36, 8), "\x1b[74;36;10;1;8;1_"),
        (press(KeyM, 77, 50, 8), "\x1b[77;50;13;1;8;1_"),
        (press(Enter, 13, 28, 16), "\x1b[13;28;13;1;16;1_"),
        (press(Enter, 13, 28, 8), "\x1b[13;28;10;1;8;1_"),
        (press(Enter, 13, 28, 0), "\x1b[13;28;13;1;0;1_"),
        (press(KeyH, 72, 35, 8), "\x1b[72;35;8;1;8;1_"),
        (press(Backspace, 8, 14, 8), "\x1b[8;14;127;1;8;1_"),
        (press(KeyI, 73, 23, 8), "\x1b[73;23;9;1;8;1_"),
        (press(Tab, 9, 15, 0), "\x1b[9;15;9;1;0;1_"),
        (press(KeyZ, 90, 44, 24), "\x1b[90;44;26;1;24;1_"),
        (press(KeyZ, 90, 44, 8), "\x1b[90;44;26;1;8;1_"),
        (press(Slash, 191, 53, 8), "\x1b[191;53;0;1;8;1_"),
        (press(Digit7, 55, 8, 8), "\x1b[55;8;0;1;8;1_"),
        (press(BracketLeft, 219, 26, 8), "\x1b[219;26;0;1;8;1_"),
        (press(Escape, 27, 1, 0), "\x1b[27;1;27;1;0;1_"),
    ] {
        assert!(keyboard.press(event, &pipe));
        assert_eq!(read(&pipe), wire);
        keyboard.release(event, &pipe);
        let (key, flags) = wire.rsplit_once(";1;").unwrap();
        assert_eq!(read(&pipe), format!("{key};0;{flags}"));
    }
}

#[test]
fn keypad_navigation_extended_and_function_keys() {
    let mut keyboard = Keyboard::default();
    let pipe = Pipe::default();
    for (mut event, text, expected) in [
        (
            press(NumpadEnter, 13, 0x11c, 0),
            None,
            "\x1b[13;28;13;1;256;1_",
        ),
        (
            press(NumpadDivide, 111, 0x135, 32),
            Some("/"),
            "\x1b[111;53;47;1;288;1_",
        ),
        (
            press(Numpad2, 98, 80, 32),
            Some("2"),
            "\x1b[98;80;50;1;32;1_",
        ),
        (press(Numpad2, 40, 80, 0), None, "\x1b[40;80;0;1;0;1_"),
        (
            press(ArrowDown, 40, 0x150, 0),
            None,
            "\x1b[40;80;0;1;256;1_",
        ),
        (press(F3, 114, 61, 26), None, "\x1b[114;61;0;1;26;1_"),
        (press(F24, 135, 118, 4), None, "\x1b[135;118;0;1;4;1_"),
    ] {
        event.text = text;
        assert!(keyboard.press(event, &pipe));
        assert_eq!(read(&pipe), expected);
        keyboard.release(event, &pipe);
        read(&pipe);
    }
}

#[test]
fn modifiers_locks_altgr_and_unicode_use_the_message_state() {
    let mut state = [0; 256];
    for (vk, bits, flag) in [
        (0xa5, 128, 1),
        (0xa4, 128, 2),
        (0xa3, 128, 4),
        (0xa2, 128, 8),
        (0x10, 128, 16),
        (0x90, 1, 32),
        (0x91, 1, 64),
        (0x14, 1, 128),
    ] {
        state[vk] = bits;
        assert_eq!(key_state(&state), flag);
        state[vk] = 0;
    }
    state[0xa5] = 128;
    state[0xa2] = 128;
    let mut event = press(KeyQ, 81, 16, key_state(&state));
    let mut keyboard = Keyboard::default();
    let pipe = Pipe::default();
    event.text = Some("@");
    assert!(keyboard.press(event, &pipe));
    keyboard.release(event, &pipe);
    assert_eq!(read(&pipe), "\x1b[81;16;64;1;9;1_\x1b[81;16;64;0;9;1_");
    event.text = Some("🙂");
    event.count = 2;
    assert!(keyboard.press(event, &pipe));
    keyboard.release(event, &pipe);
    let pair = "\x1b[81;16;55357;1;9;1_\x1b[81;16;56898;1;9;1_";
    assert_eq!(read(&pipe), format!("{pair}{pair}\x1b[81;16;0;0;9;1_"));
    event.count = u16::MAX;
    assert!(!keyboard.press(event, &pipe));
    assert!(read(&pipe).is_empty());
}

#[test]
fn repeat_and_release_follow_the_original_press_under_pressure() {
    let mut event = press(KeyJ, 74, 36, 8);
    let mut keyboard = Keyboard::default();
    let pipe = Pipe::default();
    assert!(keyboard.press(event, &pipe));
    event.repeat = true;
    event.count = 9;
    assert!(keyboard.press(event, &pipe));
    assert_eq!(read(&pipe), "\x1b[74;36;10;1;8;1_\x1b[74;36;10;1;8;9_");
    assert!(pipe.push(&vec![0; MIB - RELEASE_BYTES]));
    assert!(!keyboard.press(event, &pipe));
    assert!(!pipe.push(b"x"));
    event.key.flags = 0;
    event.key.vk = 75;
    keyboard.release(event, &pipe);
    pipe.take(MIB - RELEASE_BYTES);
    assert_eq!(read(&pipe), "\x1b[74;36;10;0;0;1_");
    assert!(keyboard.press(event, &pipe));
    keyboard.release(event, &pipe);
    assert!(read(&pipe).is_empty());
}

#[test]
fn layout_and_control_characters_do_not_override_key_identity() {
    let mut keyboard = Keyboard::default();
    let pipe = Pipe::default();
    // A non-US layout can emit J on the physical Q key.
    let mut event = press(KeyQ, 74, 16, 8);
    event.text = Some("\n");
    assert!(keyboard.press(event, &pipe));
    keyboard.release(event, &pipe);
    assert_eq!(read(&pipe), "\x1b[74;16;10;1;8;1_\x1b[74;16;10;0;8;1_");
    let mut event = press(BracketLeft, 219, 26, 8);
    event.text = Some("\x1b");
    assert!(keyboard.press(event, &pipe));
    keyboard.release(event, &pipe);
    assert_eq!(read(&pipe), "\x1b[219;26;27;1;8;1_\x1b[219;26;27;0;8;1_");
}

#[test]
fn release_budget_is_bounded_and_failed_presses_have_no_release() {
    use winit::keyboard::NativeKeyCode;
    let pipe = Pipe::default();
    let mut keyboard = Keyboard::default();
    let mut event = press(F1, 112, 59, 0);
    for code in 0..MAX_HELD {
        event.physical = PhysicalKey::Unidentified(NativeKeyCode::Windows(code as u16));
        assert!(keyboard.press(event, &pipe));
    }
    event.physical = PhysicalKey::Code(F1);
    assert!(!keyboard.press(event, &pipe));
    pipe.take(MIB);
    keyboard.release(event, &pipe);
    assert!(read(&pipe).is_empty());
    assert!(pipe.push(&vec![0; MIB - MAX_HELD * RELEASE_BYTES]));
    keyboard.reset(Some(&pipe), true);
    pipe.take(MIB - MAX_HELD * RELEASE_BYTES);
    assert_eq!(read(&pipe), "\x1b[112;59;0;0;0;1_".repeat(MAX_HELD));
    assert!(pipe.push(&vec![0; MIB]));
}
