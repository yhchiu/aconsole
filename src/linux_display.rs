//! winit allows one event loop per process. On older Wayland desktops
//! without stable xdg-shell, retry once with X11 if that is available.
use std::{ffi::OsStr, process::Command};

pub fn retry() -> Option<Command> {
    let set = |name| std::env::var_os(name).is_some_and(|s| !s.is_empty());
    fallback(
        set("DISPLAY"),
        set("WAYLAND_DISPLAY"),
        std::env::var_os("WAYLAND_SOCKET").is_some(),
        std::env::args_os().skip(1),
    )
}

fn fallback(
    x11: bool,
    wayland: bool,
    inherited_socket: bool,
    args: impl IntoIterator<Item = impl AsRef<OsStr>>,
) -> Option<Command> {
    if !x11 || !wayland || inherited_socket {
        return None;
    }
    let mut cmd = Command::new("/proc/self/exe");
    // An absent variable lets EGL rediscover wayland-0 even when winit
    // selects X11. An explicit empty name keeps both on X11 and stops retries.
    cmd.env("WAYLAND_DISPLAY", "").args(args);
    Some(cmd)
}

#[test]
fn retry_only_mixed_desktops_and_preserve_child_arguments() {
    let args = ["-e", "sh", "-c", "echo two words"];
    let cmd = fallback(true, true, false, args).unwrap();
    assert!(cmd.get_args().eq(args));
    assert_eq!(
        cmd.get_envs().next(),
        Some((OsStr::new("WAYLAND_DISPLAY"), Some(OsStr::new(""))))
    );
    for (x, wl, fd) in [
        (true, false, false),
        (false, true, false),
        (true, true, true),
    ] {
        assert!(fallback(x, wl, fd, args).is_none());
    }
}
