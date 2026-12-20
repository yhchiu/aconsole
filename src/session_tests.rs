use super::*;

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
            assert_eq!(app.active().error, Some(code.to_string()));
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
        assert_eq!(tab.error, Some(code.to_string()));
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
    assert_eq!(app.active().error.as_deref(), Some("0"));
}
