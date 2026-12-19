//! Shared desktop identity for the terminal and the standalone settings editor.
use winit::window::{Window, WindowAttributes};

#[cfg(windows)]
pub fn attributes() -> WindowAttributes {
    use winit::dpi::PhysicalSize;
    use winit::platform::windows::{IconExtWindows, WindowAttributesExtWindows};
    use winit::window::Icon;

    // winresource assigns ID 1 to the executable's primary icon group.
    let icon = |size| Icon::from_resource(1, Some(PhysicalSize::new(size, size))).ok();
    Window::default_attributes()
        .with_window_icon(icon(32))
        .with_taskbar_icon(icon(64))
}

#[cfg(target_os = "linux")]
pub fn attributes() -> WindowAttributes {
    use winit::platform::wayland::WindowAttributesExtWayland;
    use winit::window::Icon;

    const PIXELS: &[u8; 64 * 64 * 4] = include_bytes!("../assets/icon/aconsole-64.rgba");
    let icon = Icon::from_rgba(PIXELS.to_vec(), 64, 64).expect("embedded RGBA icon");
    // X11 receives the pixels directly. Wayland matches the app ID to aconsole.desktop.
    Window::default_attributes()
        .with_name("aconsole", "aconsole")
        .with_window_icon(Some(icon))
}

#[cfg(not(any(windows, target_os = "linux")))]
pub fn attributes() -> WindowAttributes {
    Window::default_attributes()
}

#[cfg(any(windows, target_os = "linux"))]
#[test]
fn desktop_window_has_an_embedded_icon() {
    assert!(attributes().window_icon.is_some());
}
