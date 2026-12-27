use super::*;
use winit::keyboard::KeyCode;

#[cfg(windows)]
#[test]
fn conpty_preserves_control_chords_and_escape_does_not_wait() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("keys.ps1"),
        r#"
[IO.File]::WriteAllText("$pwd\ready", "")
foreach ($name in 'first','second','m','shift','h','i','z','slash','escape','enter') {
    $key = [Console]::ReadKey($true)
    [IO.File]::WriteAllText("$pwd\$name", "$([int]$key.Key) $([int]$key.KeyChar) $([int]$key.Modifiers)")
}
"#,
    )
    .unwrap();
    let mut app = App::fixture(
        dir.path().join("test.toml"),
        "powershell.exe -NoProfile -ExecutionPolicy Bypass -File keys.ps1",
    );
    app.c.tabs.close_on_exit = "never".into();
    app.pump_until(|a| a.active().screen.win32_input() && dir.path().join("ready").exists());
    use KeyCode::*;
    use input::win32::{Event, press};
    let send = |app: &mut App, e: Event<'_>| {
        app.mods = Mods::empty();
        app.mods.set(Mods::CONTROL, e.key.flags & 8 != 0);
        app.mods.set(Mods::SHIFT, e.key.flags & 16 != 0);
        let logical = Key::Unidentified(winit::keyboard::NativeKey::Unidentified);
        app.win32_event(e, "", &logical);
        app.win32_event(Event { down: false, ..e }, "", &logical);
    };
    for key in [
        press(KeyJ, 74, 36, 8),
        press(KeyJ, 74, 36, 8),
        press(KeyM, 77, 50, 8),
        press(Enter, 13, 28, 16),
        press(KeyH, 72, 35, 8),
        press(KeyI, 73, 23, 8),
        press(KeyZ, 90, 44, 24),
        press(Slash, 191, 53, 8),
        press(Escape, 27, 1, 0),
    ] {
        send(&mut app, key);
    }
    app.pump_until(|_| dir.path().join("escape").exists());
    send(&mut app, press(Enter, 13, 28, 0));
    app.pump_until(|a| a.active().finished.is_some());
    assert_eq!(app.active().finished, Some(Ok(0)));
    for (name, expected) in [
        ("first", "74 10 4"),
        ("second", "74 10 4"),
        ("m", "77 13 4"),
        ("shift", "13 13 2"),
        ("h", "72 8 4"),
        ("i", "73 9 4"),
        ("z", "90 26 6"),
        ("slash", "191 0 4"),
        ("escape", "27 27 0"),
        ("enter", "13 13 0"),
    ] {
        assert_eq!(
            std::fs::read_to_string(dir.path().join(name)).unwrap(),
            expected,
            "{name}"
        );
    }
}

#[test]
fn exit_banner_wraps_without_losing_either_action() {
    for lang in [Lang(true), Lang(false)] {
        let text = lang.session_end(&Ok(u32::MAX));
        for cols in [37, 77] {
            let lines = banner_lines(&text, cols, 3);
            assert_eq!(lines.join(" "), text);
            assert!(lines.iter().all(|line| cells(line) <= cols));
        }
        assert_eq!(banner_lines(&text, 0, 1), [""]);
    }
}

#[test]
fn escape_only_dismisses_ui_and_selection_on_finished_tabs() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::fixture(dir.path().join("test.toml"), "exit 7");
    app.pump_until(|a| a.active().finished.is_some());
    let id = app.active().id;
    let dismiss = |app: &mut App| {
        app.mods = Mods::CONTROL;
        app.key("d", "\x04");
        app.mods = Mods::empty();
        app.key("escape", "");
        assert_eq!(app.active().id, id);
    };
    selection::all(&mut app.tab().screen);
    app.act("search");
    dismiss(&mut app);
    assert!(app.find.is_none());
    app.popup(0, 0, 0);
    dismiss(&mut app);
    assert!(app.menu.is_none());
    app.close(false);
    assert!(app.dialog.is_some());
    dismiss(&mut app);
    assert!(app.dialog.is_none());
    assert!(selection::range(&app.active().screen).is_some());

    let esc = KeyCode::Escape.into();
    for repeat in [false, true] {
        assert!(app.accept_key(esc, true, repeat));
        app.key("escape", "");
        assert_eq!(app.active().id, id);
        assert!(app.active().screen.term.selection.is_none());
    }
}

#[test]
fn ctrl_d_closes_one_finished_tab_per_press_without_confirmation() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::fixture(dir.path().join("test.toml"), "exit 0");
    app.c.tabs.close_on_exit = "never".into();
    assert!(app.c.tabs.confirm_close);
    let first = app.active().id;
    let second = Tab::spawn(
        &app.c,
        app.size,
        app.wake.clone(),
        String::new(),
        app.active().command.clone(),
    );
    let next = second.id;
    app.tabs.push(second);
    app.pump_until(|a| a.tabs.iter().all(|t| t.io.is_none()));
    assert_eq!(app.active().id, first);
    assert_eq!(app.tabs[1].activity, Activity::Ended);

    let d = KeyCode::KeyD.into();
    for mods in [
        Mods::empty(),
        Mods::CONTROL | Mods::SHIFT,
        Mods::CONTROL | Mods::ALT,
        Mods::CONTROL | Mods::SUPER,
    ] {
        app.mods = mods;
        assert!(app.accept_key(d, true, false));
        app.key("d", "d");
        assert!(app.accept_key(d, false, false));
        assert_eq!(app.active().id, first);
    }

    app.mods = Mods::CONTROL;
    assert!(app.accept_key(d, true, false));
    app.key("d", "\x04");
    assert!(app.dialog.is_none());
    assert_eq!(app.active().id, next);
    for repeat in [true, true, false] {
        assert!(!app.accept_key(d, true, repeat));
    }
    assert!(app.accept_key(d, false, false));
    assert!(app.accept_key(d, true, false));
    app.key("d", "\x04");
    assert!(app.tabs.is_empty());
}

#[cfg(target_os = "linux")]
#[test]
fn ctrl_d_that_sent_eof_must_be_released_before_closing_the_output() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::fixture(dir.path().join("test.toml"), "read line || exit 7");
    let d = KeyCode::KeyD.into();
    app.mods = Mods::CONTROL;
    assert!(app.accept_key(d, true, false));
    app.key("d", "\x04");
    app.pump_until(|a| a.active().finished.is_some());
    assert_eq!(app.active().finished, Some(Ok(7)));
    assert!(!app.accept_key(d, true, true));
    // A second key-down without a release is not a fresh press, even when
    // the backend did not flag it as a repeat.
    assert!(!app.accept_key(d, true, false));
    assert!(app.accept_key(d, false, false));
    assert!(app.accept_key(d, true, false));
    app.key("d", "\x04");
    assert!(app.tabs.is_empty());
}

#[test]
fn enter_restarts_the_same_command_in_a_fresh_session() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::fixture(dir.path().join("test.toml"), "exit 7");
    app.tab().name = "Build".into();
    app.tab().color = 2;
    app.pump_until(|a| a.active().io.is_none());
    let id = app.active().id;
    app.key("enter", "");
    assert_ne!(app.active().id, id);
    assert!(app.active().io.is_some() && app.active().finished.is_none());
    assert_eq!(app.active().name, "Build");
    assert_eq!(app.active().color, 2);
    app.pump_until(|a| a.active().io.is_none());
    assert_eq!(app.active().finished, Some(Ok(7)));
}

#[test]
fn always_keeps_startup_and_pty_failures_restartable() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::fixture(dir.path().join("test.toml"), "exit 7");
    app.c.tabs.close_on_exit = "always".into();
    let failure = Err("PTY write failed".into());
    assert!(!app.tabs[0].finish(failure.clone(), &app.c.tabs));
    assert!(app.active().io.is_none());
    assert_eq!(app.active().finished, Some(failure));
    app.key("enter", "");
    assert!(app.active().io.is_some());
    app.pump_until(|a| a.tabs.is_empty());

    let cmd = portable_pty::CommandBuilder::new(dir.path().join("missing-program"));
    let tab = Tab::spawn(&app.c, app.size, app.wake.clone(), String::new(), cmd);
    let id = tab.id;
    app.tabs.push(tab);
    app.pump();
    assert!(matches!(app.active().finished, Some(Err(_))));
    app.key("enter", "");
    assert_ne!(app.active().id, id);
    assert!(matches!(app.active().finished, Some(Err(_))));
    app.key("escape", "");
    assert!(app.active().finished.is_some());
    app.mods = Mods::CONTROL;
    app.key("d", "\x04");
    assert!(app.tabs.is_empty());
}

#[test]
fn close_policy_releases_both_pty_queues() {
    let dir = tempfile::tempdir().unwrap();
    for (policy, code, closes) in [
        ("success", 0, true),
        ("success", 7, false),
        ("always", 0, true),
        ("always", 7, true),
        ("never", 0, false),
        ("never", 7, false),
    ] {
        // This command works in both cmd.exe and /bin/sh.
        let mut app = App::fixture(dir.path().join("settings.toml"), &format!("exit {code}"));
        app.c.tabs.close_on_exit = policy.into();
        let session = app.active().io.as_ref().unwrap();
        let input = Arc::downgrade(&session.input);
        let output = Arc::downgrade(&session.output);
        app.pump_until(|a| a.tabs.is_empty() || a.active().io.is_none());
        assert_eq!(app.tabs.is_empty(), closes, "{policy} {code}");
        assert!(app.dialog.is_none());
        if !closes {
            assert_eq!(app.active().finished, Some(Ok(code)));
        }
        let deadline = Instant::now() + Duration::from_secs(5);
        while input.strong_count() != 0 || output.strong_count() != 0 {
            assert!(
                Instant::now() < deadline,
                "PTY workers still own the queues"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

#[test]
fn retained_screen_includes_last_output() {
    let dir = tempfile::tempdir().unwrap();
    for code in [0, 7] {
        let mut app = App::fixture(
            dir.path().join("settings.toml"),
            &format!("echo FINAL && exit {code}"),
        );
        app.c.tabs.close_on_exit = "never".into();
        app.pump_until(|a| a.active().io.is_none());
        let tab = app.active();
        assert_eq!(tab.finished, Some(Ok(code)));
        let text: String = tab.screen.term.grid().display_iter().map(|c| c.c).collect();
        assert!(
            text.contains("FINAL"),
            "missing final output for exit {code}"
        );
    }
}

#[cfg(target_os = "linux")]
#[test]
fn hot_reload_applies_to_running_sessions_and_leaves_retained_output_alone() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::fixture(dir.path().join("test.toml"), "read line && exit 0");
    let id = app.active().id;
    let pid = app.active().io.as_ref().unwrap().pid;
    let mut config = app.c.clone();
    app.act("zoom_in");
    let zoom = app.c.font.size;
    let evictions = app.fonts.evictions;
    config.tabs.close_on_exit = "never".into();
    assert!(app.apply_config(config.clone()));
    assert!(!app.apply_config(config.clone()));
    assert_eq!(app.active().id, id);
    assert_eq!(app.active().io.as_ref().unwrap().pid, pid);
    assert_eq!(app.c.font.size, zoom);
    assert_eq!(app.fonts.evictions, evictions);
    app.key("enter", "");
    app.pump_until(|a| a.active().io.is_none());
    config.tabs.close_on_exit = "always".into();
    assert!(app.apply_config(config));
    app.pump();
    assert_eq!(app.active().id, id);
    assert_eq!(app.active().finished, Some(Ok(0)));
}
