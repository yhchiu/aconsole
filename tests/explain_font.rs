use std::process::{Command, Output};

/// Without a display, so opening a window would fail.
fn aconsole(args: &[&str], dir: &std::path::Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_aconsole"))
        .args(args)
        .current_dir(dir)
        .env("XDG_CONFIG_HOME", dir)
        .env("APPDATA", dir)
        .env_remove("DISPLAY")
        .env_remove("WAYLAND_DISPLAY")
        .env_remove("WAYLAND_SOCKET")
        .output()
        .unwrap()
}

#[test]
fn explains_fonts_without_a_desktop_and_exits() {
    let dir = tempfile::tempdir().unwrap();
    let text = "A\u{1b}[31mB";
    let out = aconsole(&["--explain-font", text], dir.path());
    assert!(out.status.success(), "{out:?}");
    let shown = String::from_utf8(out.stdout).unwrap();
    let lines: Vec<_> = shown.lines().collect();
    assert_eq!(lines.len(), 7, "{shown}");
    assert!(lines[0].starts_with("A ") && lines[0].ends_with("U+0041  JetBrains Mono NL"));
    assert!(lines[1].starts_with("\\u{1b}") && !shown.contains('\u{1b}'));

    // The same settings as the terminal, from a relative path.
    std::fs::write(dir.path().join("a.toml"), "[ui]\nlanguage='zh-TW'\n").unwrap();
    let out = aconsole(&["--config", "a.toml", "--explain-font", "\t"], dir.path());
    assert!(String::from_utf8(out.stdout).unwrap().contains("不繪製"));

    std::fs::write(dir.path().join("b.toml"), "[font]\ncjk_locale='tw'\n").unwrap();
    let out = aconsole(&["--explain-font", "A", "--config", "b.toml"], dir.path());
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    assert!(
        String::from_utf8(out.stderr)
            .unwrap()
            .contains("font.cjk_locale")
    );

    let out = aconsole(&["--explain-font", "A", "--title", "B"], dir.path());
    assert_eq!(out.status.code(), Some(2));
    assert!(
        String::from_utf8(out.stderr)
            .unwrap()
            .contains("--explain-font")
    );
    // Nothing was left behind, such as a settings lock or a window size.
    let mut files: Vec<_> = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|f| f.unwrap().file_name())
        .collect();
    files.sort();
    assert_eq!(files, ["a.toml", "b.toml"]);
}
