//! Run under a dedicated 24-bit Xvfb with no window manager.
#![cfg(target_os = "linux")]

use std::{
    process::{Child, Command},
    time::{Duration, Instant},
};
use x11rb::{
    connection::Connection,
    protocol::xproto::{AtomEnum, ConnectionExt, ImageFormat, Window},
};

fn check_frame(conn: &impl Connection, root: Window, app: &mut Child, terminal: bool) -> bool {
    let pid = conn
        .intern_atom(false, b"_NET_WM_PID")
        .unwrap()
        .reply()
        .unwrap()
        .atom;
    let deadline = Instant::now() + Duration::from_secs(8);
    while Instant::now() < deadline && app.try_wait().unwrap().is_none() {
        std::thread::sleep(Duration::from_millis(50));
        let tree = conn.query_tree(root).unwrap().reply().unwrap();
        for window in tree.children {
            let Ok(owner) = conn
                .get_property(false, window, pid, AtomEnum::CARDINAL, 0, 1)
                .unwrap()
                .reply()
            else {
                continue;
            };
            if owner.value32().and_then(|mut ids| ids.next()) != Some(app.id()) {
                continue;
            }
            // The window can be mapped before the first frame arrives.
            let size = conn.get_geometry(window).unwrap().reply().unwrap();
            let y = if terminal { size.height as i16 - 34 } else { 0 };
            let Ok(image) = conn
                .get_image(ImageFormat::Z_PIXMAP, window, 8, y, 32, 26, u32::MAX)
                .unwrap()
                .reply()
            else {
                continue;
            };
            let (pixels, _) = image.data.as_chunks::<4>();
            if terminal {
                if pixels
                    .iter()
                    .filter(|p| p[2] > 220 && p[1] < 32 && p[0] < 32)
                    .count()
                    > 100
                {
                    return true;
                }
            } else if pixels.iter().filter(|p| p[1] < 128).count() > 15
                && pixels.iter().filter(|p| p[1] > 200).count() > 400
            {
                // Require both dark heading text and light panel pixels.
                return true;
            }
        }
    }
    false
}

#[test]
#[ignore = "requires xvfb-run and Mesa software OpenGL"]
fn non_square_terminal_and_settings_textures() {
    let (conn, screen) = x11rb::connect(None).unwrap();
    let screen = &conn.setup().roots[screen];
    assert_eq!(screen.root_depth, 24);
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("test.toml");
    let bin = std::env::var_os("ACONSOLE_TEST_BINARY")
        .unwrap_or_else(|| env!("CARGO_BIN_EXE_aconsole").into());
    let mut failures = Vec::new();
    for (name, language, adapter) in [
        ("terminal", "en", Some("adapter Gl Cpu")),
        ("automatic", "en", Some("adapter X11 Cpu")),
        ("settings", "en", None),
        ("settings", "zh-TW", None),
    ] {
        std::fs::write(&config, format!("[ui]\nlanguage='{language}'\n")).unwrap();
        let mut cmd = Command::new(&bin);
        cmd.env_remove("WAYLAND_DISPLAY")
            .env_remove("WAYLAND_SOCKET")
            .env("XDG_RUNTIME_DIR", dir.path())
            .env("XDG_CONFIG_HOME", dir.path())
            .env("WINIT_X11_SCALE_FACTOR", "1")
            .env_remove("WGPU_ADAPTER_NAME")
            .env("WGPU_BACKEND", "gl")
            .env("LIBGL_ALWAYS_SOFTWARE", "1")
            .env("MESA_GL_VERSION_OVERRIDE", "3.3")
            .arg("--config")
            .arg(&config);
        if name == "automatic" {
            // Exercise GL-only Mesa even on hosts with software Vulkan.
            cmd.env_remove("WGPU_BACKEND")
                .env("VK_ICD_FILENAMES", "/dev/null")
                .env("VK_DRIVER_FILES", "/dev/null");
        }
        let terminal = adapter.is_some();
        if terminal {
            // Paint a bright strip on the last row of the default 80x24 grid.
            cmd.env("ACONSOLE_BENCH", "1")
                .stdout(std::process::Stdio::piped())
                .args([
                    "-e",
                    "/bin/sh",
                    "-c",
                    r"printf '\033[24;1H\033[48;2;255;0;0m    '; exec /bin/cat",
                ]);
        } else {
            cmd.arg("--settings");
        }
        let mut app = cmd.spawn().unwrap();
        let visible = check_frame(&conn, screen.root, &mut app, terminal);
        let _ = app.kill();
        let output = app.wait_with_output().unwrap();
        if let Some(adapter) = adapter {
            assert_eq!(String::from_utf8(output.stdout).unwrap().trim(), adapter);
        }
        if !visible {
            failures.push((name, language));
        }
    }
    assert!(failures.is_empty(), "missing pixels in {failures:?}");
}
