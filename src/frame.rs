//! Terminal window borders, pointer shapes and native gestures.
use super::*;
use bar::{Hit, Rect};
use winit::window::{CursorIcon, ResizeDirection};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
    Minimize,
    Maximize,
    Close,
}

#[derive(Clone, Copy)]
enum Press {
    Button(Control),
    Move((u32, u32)),
}

#[derive(Default)]
pub struct Frame {
    pub maximized: bool,
    pressed: Option<Press>,
    pub last_click: Option<(Instant, (u32, u32))>,
    cursor: CursorIcon,
    pub pointer_inside: bool,
    // Bounds from the last paint, so pointer motion never has to lay out text.
    pub overlays: [Rect; 6],
}

fn edge(size: PhysicalSize<u32>, (x, y): (u32, u32), border: u32) -> Option<ResizeDirection> {
    use ResizeDirection::*;
    if x >= size.width || y >= size.height {
        return None;
    }
    let west = x < border;
    let east = size.width - x <= border;
    let north = y < border;
    let south = size.height - y <= border;
    match (west, east, north, south) {
        (true, _, true, _) => Some(NorthWest),
        (true, _, _, true) => Some(SouthWest),
        (_, true, true, _) => Some(NorthEast),
        (_, true, _, true) => Some(SouthEast),
        (true, ..) => Some(West),
        (_, true, ..) => Some(East),
        (_, _, true, _) => Some(North),
        (_, _, _, true) => Some(South),
        _ => None,
    }
}

impl App {
    fn fullscreen(&self) -> bool {
        self.window
            .as_ref()
            .is_some_and(|w| w.fullscreen().is_some())
    }

    pub fn border_width(&self) -> u32 {
        if self.c.window.show_border && !self.frame.maximized && !self.fullscreen() {
            self.px(1.).max(1)
        } else {
            0
        }
    }

    pub fn draw_window_border(&self, c: &mut Canvas, d: u32) {
        if d == 0 {
            return;
        }
        let colors = &self.c.ui.colors;
        let color = if self.focused {
            colors.window_border
        } else {
            colors.unfocused_window_border
        }
        .unwrap_or_else(|| automatic_window_border(self.c.colors.background, self.focused));
        let (w, h) = (c.width, c.height);
        c.rect(0, 0, w, d, color);
        c.rect(0, h.saturating_sub(d), w, d, color);
        let sides = h.saturating_sub(2 * d);
        c.rect(0, d, d, sides, color);
        c.rect(w.saturating_sub(d), d, d, sides, color);
    }

    pub fn frameless(&self) -> bool {
        self.c.window.hide_title_bar && !self.fullscreen()
    }

    fn resize_edge(&self) -> Option<ResizeDirection> {
        if self.frame.maximized {
            return None;
        }
        let direction = edge(self.extent, self.pointer, self.px(4.).max(1))?;
        if !self.frameless() {
            return None;
        }
        if direction == ResizeDirection::East
            && self.track().is_some_and(|r| r.contains(self.pointer))
        {
            return None;
        }
        Some(direction)
    }

    fn over_terminal_cells(&self) -> bool {
        let (x, y, w, h) = self.margins();
        // Clip the minimum grid size to the available space in very small windows.
        let width = (self.cell.0 * self.size.0 as u32).min(self.extent.width.saturating_sub(w));
        let height = (self.cell.1 * self.size.1 as u32).min(self.extent.height.saturating_sub(h));
        Rect(x, y, width, height).contains(self.pointer)
            && !(self.find.is_some() && self.find_box().outer.contains(self.pointer))
            && !self.frame.overlays.iter().any(|r| r.contains(self.pointer))
    }

    fn pointer_icon(&self) -> CursorIcon {
        if !self.frame.pointer_inside
            || self.menu.is_some()
            || self.list.is_some()
            || self.dialog.is_some()
            || self.scrubbing
            || self.drag.is_some()
            || self.frame.pressed.is_some()
            || self.recovery.blocked()
            || self.tabs.is_empty()
        {
            return CursorIcon::Default;
        }
        if self.selecting.is_none()
            && self.local_button.is_none()
            && self.report.is_none()
            && let Some(edge) = self.resize_edge()
        {
            return edge.into();
        }
        if self.c.mouse.cursor == "text" && self.over_terminal_cells() {
            CursorIcon::Text
        } else {
            CursorIcon::Default
        }
    }

    /// Returns true only when the window needs a different pointer.
    pub fn refresh_cursor(&mut self) -> bool {
        let icon = self.pointer_icon();
        if self.frame.cursor == icon {
            return false;
        }
        self.frame.cursor = icon;
        if let Some(w) = &self.window {
            w.set_cursor(icon);
        }
        true
    }

    pub fn has_resize_cursor(&self) -> bool {
        !matches!(self.frame.cursor, CursorIcon::Default | CursorIcon::Text)
    }

    pub fn cancel_frame_input(&mut self) {
        self.cancel_stats_press();
        self.frame.last_click = None;
        self.frame.pressed = None;
    }

    fn window_control(&mut self, control: Control) {
        if control == Control::Close {
            self.close(true);
        } else if let Some(w) = &self.window {
            if control == Control::Minimize {
                w.set_minimized(true);
            } else {
                w.set_maximized(!w.is_maximized());
            }
        }
    }

    pub fn begin_resize(&mut self) -> bool {
        let Some(direction) = self.resize_edge() else {
            return false;
        };
        self.frame.last_click = None;
        if let Some(w) = &self.window {
            let _ = w.drag_resize_window(direction);
        }
        true
    }

    pub fn frame_press(&mut self, hit: Option<Hit>) -> bool {
        let previous = self.frame.last_click.take();
        match hit {
            Some(Hit::Window(control)) => self.frame.pressed = Some(Press::Button(control)),
            Some(_) => return false,
            None => {
                let (x, y) = self.pointer;
                let tolerance = self.px(4.);
                if previous.is_some_and(|(at, (a, b))| {
                    at.elapsed() < Duration::from_millis(450)
                        && x.abs_diff(a) <= tolerance
                        && y.abs_diff(b) <= tolerance
                }) {
                    self.window_control(Control::Maximize);
                } else {
                    self.frame.pressed = Some(Press::Move(self.pointer));
                }
            }
        }
        true
    }

    pub fn frame_motion(&mut self) -> bool {
        match self.frame.pressed {
            None => return false,
            Some(Press::Button(_)) => {
                self.hover_bar();
            }
            Some(Press::Move((x, y))) => {
                // Starting a native move on the first click lets some window
                // managers take focus and swallow the second click.
                let (a, b) = self.pointer;
                if x.abs_diff(a).max(y.abs_diff(b)) > self.px(3.) {
                    self.frame.pressed = None;
                    if let Some(w) = &self.window {
                        let _ = w.drag_window();
                    }
                }
            }
        }
        true
    }

    pub fn frame_release(&mut self) -> bool {
        let Some(press) = self.frame.pressed.take() else {
            return false;
        };
        if self.menu.is_none() && self.list.is_none() && self.dialog.is_none() && self.frameless() {
            match press {
                Press::Move(origin) => self.frame.last_click = Some((Instant::now(), origin)),
                Press::Button(control) if self.hit() == Some(Hit::Window(control)) => {
                    self.window_control(control)
                }
                _ => (),
            }
        }
        true
    }
}

#[test]
fn inner_border_changes_only_the_outer_strip() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::fixture(dir.path().join("config.toml"), "exit 0");
    app.c.scrolling.show_scrollbar = "always".into();
    app.c.ui.colors.window_border = Some([23, 45, 67]);
    app.c.ui.colors.unfocused_window_border = Some([89, 12, 34]);
    for (dpi, d, hide) in [(1., 1, false), (1.5, 2, true), (2., 2, false)] {
        app.scale(dpi);
        app.c.window.hide_title_bar = hide;
        let (_, _, dx, dy) = app.margins();
        let (w, h) = (dx + 80 * app.cell.0, dy + 24 * app.cell.1);
        app.extent = PhysicalSize::new(w, h);
        let mut plain = vec![0; (4 * w * h) as usize];
        let mut bordered = plain.clone();
        for (focused, bgra, color) in [
            (true, false, [23, 45, 67, 255]),
            (false, true, [34, 12, 89, 255]),
        ] {
            app.focus_changed(focused);
            app.c.window.show_border = false;
            app.paint(&mut plain, bgra);
            app.c.window.show_border = true;
            app.paint(&mut bordered, bgra);
            for (i, pixel) in bordered.as_chunks::<4>().0.iter().enumerate() {
                let (x, y) = (i as u32 % w, i as u32 / w);
                if x < d || x >= w - d || y < d || y >= h - d {
                    assert_eq!(*pixel, color);
                } else {
                    assert_eq!(pixel, &plain[i * 4..i * 4 + 4]);
                }
            }
            app.frame.maximized = true;
            app.paint(&mut bordered, bgra);
            assert_eq!(bordered[..4], plain[..4]);
            app.frame.maximized = false;
        }
    }
    app.extent = PhysicalSize::new(1, 1);
    let mut tiny = [0; 4];
    app.paint(&mut tiny, false);
    assert_eq!(tiny, [89, 12, 34, 255]);
}

#[test]
fn automatic_border_stands_out_more_when_focused() {
    assert_eq!(automatic_window_border([0; 3], true), [96; 3]);
    assert_eq!(automatic_window_border([0; 3], false), [56; 3]);
    for scheme in aconsole::scheme::SCHEMES {
        let bg = scheme.colors.background;
        let contrast = |focus| (luma(automatic_window_border(bg, focus)) - luma(bg)).abs();
        assert!(contrast(true) > contrast(false) && contrast(false) > 0.1);
    }
}

#[test]
fn resize_borders_have_four_sides_and_four_corners() {
    use ResizeDirection::*;
    let size = PhysicalSize::new(800, 600);
    for (point, direction) in [
        ((0, 0), NorthWest),
        ((799, 0), NorthEast),
        ((0, 599), SouthWest),
        ((799, 599), SouthEast),
        ((3, 300), West),
        ((796, 300), East),
        ((400, 3), North),
        ((400, 596), South),
    ] {
        assert_eq!(edge(size, point, 4), Some(direction));
    }
    for point in [(4, 4), (795, 595), (800, 0), (0, 600)] {
        assert_eq!(edge(size, point, 4), None);
    }
}

#[cfg(all(test, target_os = "linux"))]
#[test]
fn text_pointer_stays_within_the_grid_and_skips_unchanged_icons() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::fixture(dir.path().join("config.toml"), "exec cat");
    app.c.mouse.cursor = "text".into();
    app.c.ui.show_menu_bar = true;
    app.c.scrolling.show_scrollbar = "always".into();
    app.frame.pointer_inside = true;
    for side in ["top", "bottom", "left", "right"] {
        app.c.tabs.position = side.into();
        let (x, y, w, h) = app.margins();
        let right = x + app.cell.0 * app.size.0 as u32;
        let bottom = y + app.cell.1 * app.size.1 as u32;
        app.extent = PhysicalSize::new(right - x + w, bottom - y + h);
        app.pointer = (x, y);
        assert!(app.refresh_cursor());
        assert_eq!(app.frame.cursor, CursorIcon::Text);
        app.pointer = (right - 1, bottom - 1);
        assert!(!app.refresh_cursor());
        let Rect(tx, ty, _, _) = app.track().unwrap();
        let Rect(bx, by, _, _) = app.bar().area;
        for p in [
            (x - 1, y),
            (right, y),
            (x, bottom),
            (x, 1),
            (tx, ty),
            (bx, by),
        ] {
            app.pointer = p;
            app.refresh_cursor();
            assert_eq!(app.frame.cursor, CursorIcon::Default, "{side} {p:?}");
        }
    }
}

#[cfg(all(test, target_os = "linux"))]
#[test]
fn stationary_pointer_follows_overlays_and_leaving_the_window() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::fixture(dir.path().join("config.toml"), "exec cat");
    app.extent = PhysicalSize::new(820, 522);
    app.c.mouse.cursor = "text".into();
    let Rect(x, y, _, _) = app.find_box().outer;
    app.pointer = (x + 10, y + 10);
    app.motion();
    assert_eq!(app.frame.cursor, CursorIcon::Text);
    for key in ["search", "show_menu", "rename_tab"] {
        app.act(key);
        app.submitted();
        assert_eq!(app.frame.cursor, CursorIcon::Default, "{key}");
        app.key("escape", "");
        app.submitted();
        assert_eq!(app.frame.cursor, CursorIcon::Text, "{key}");
    }
    let (ox, oy, _, _) = app.margins();
    app.pointer = (ox + 2 * app.cell.0, oy + 2 * app.cell.1);
    let mut pixels = vec![0; (app.extent.width * app.extent.height * 4) as usize];
    app.act("diagnostics");
    app.measure(&mut None);
    app.paint(&mut pixels, true);
    app.submitted();
    assert_eq!(app.frame.cursor, CursorIcon::Default);
    app.act("diagnostics");
    app.paint(&mut pixels, true);
    app.submitted();
    assert_eq!(app.frame.cursor, CursorIcon::Text);
    app.dispatch(WindowEvent::CursorLeft {
        device_id: winit::event::DeviceId::dummy(),
    });
    assert_eq!(app.frame.cursor, CursorIcon::Default);
    assert!(!app.refresh_cursor());
}

#[cfg(all(test, target_os = "linux"))]
#[test]
fn switching_pointer_preserves_zoom_font_cache_and_tab_state() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::fixture(dir.path().join("config.toml"), "exec cat");
    let mut config = app.c.clone();
    app.extent = PhysicalSize::new(820, 522);
    app.act("zoom_in");
    app.resize();
    app.pointer = (100, 150);
    app.motion();
    let id = app.active().id;
    let zoom = app.c.font.size;
    let evictions = app.fonts.evictions;
    app.active().screen.events.0.borrow_mut().title = Some("pending".into());
    for (name, icon) in [("text", CursorIcon::Text), ("default", CursorIcon::Default)] {
        config.mouse.cursor = name.into();
        assert!(app.apply_config(config.clone()));
        assert_eq!(app.frame.cursor, icon);
        assert!(!app.apply_config(config.clone()));
        assert_eq!(app.c.font.size, zoom);
        assert_eq!(app.fonts.evictions, evictions);
        assert_eq!(app.active().id, id);
        assert_eq!(
            app.active().screen.events.0.borrow().title.as_deref(),
            Some("pending")
        );
    }
}

#[cfg(all(test, target_os = "linux"))]
#[test]
fn frame_gestures_respect_scale_scrollbar_and_tab_actions() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::fixture(dir.path().join("config.toml"), "exec cat");
    app.extent = PhysicalSize::new(1640, 1044);
    app.c.mouse.cursor = "text".into();
    app.pointer = (6, 20);
    app.motion();
    assert!(!app.has_resize_cursor());
    app.c.window.hide_title_bar = true;
    app.motion();
    assert!(!app.has_resize_cursor());
    app.scale(2.);
    app.resize();
    app.motion();
    assert!(app.has_resize_cursor());
    app.frame.maximized = true;
    app.motion();
    assert!(!app.has_resize_cursor());
    app.frame.maximized = false;
    app.c.scrolling.show_scrollbar = "always".into();
    let bar::Rect(x, y, w, _) = app.track().unwrap();
    app.pointer = (x + w - 1, y + 20);
    app.motion();
    assert!(!app.has_resize_cursor());
    app.click(MouseButton::Left, true);
    assert!(app.scrubbing);
    app.click(MouseButton::Left, false);

    app.pointer = (100, 30);
    app.click(MouseButton::Left, true);
    assert!(app.drag.is_some());
    app.click(MouseButton::Left, false);
    app.pointer = (1000, 30);
    app.click(MouseButton::Left, true);
    assert!(matches!(app.frame.pressed, Some(Press::Move(_))));
    app.pointer.0 += 12;
    app.motion();
    assert!(app.frame.pressed.is_none());
    app.click(MouseButton::Left, false);
    assert!(app.frame.last_click.is_none());
    assert!(app.drag.is_none() && app.selecting.is_none());
}

#[cfg(all(test, target_os = "linux"))]
#[test]
fn window_close_requires_matching_release_and_confirms_all_tabs() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::fixture(dir.path().join("config.toml"), "exec cat");
    app.tabs.push(Tab::spawn(
        &app.c,
        app.size,
        app.wake.clone(),
        String::new(),
        app.active().command.clone(),
    ));
    app.c.window.hide_title_bar = true;
    app.c.tabs.close_button.visible = true;
    app.extent = PhysicalSize::new(820, 522);
    for side in ["top", "bottom", "left", "right"] {
        app.c.tabs.position = side.into();
        let bar = app.bar();
        let center = |hit| {
            let bar::Rect(x, y, w, h) = bar.slots.iter().find(|(k, _)| *k == hit).unwrap().1;
            (x + w / 2, y + h / 2)
        };
        let close = center(Hit::Window(Control::Close));
        app.pointer = close;
        app.click(MouseButton::Left, true);
        assert!(app.dialog.is_none());
        app.pointer = center(Hit::Window(Control::Minimize));
        app.click(MouseButton::Left, false);
        assert!(app.dialog.is_none());
        app.pointer = close;
        app.click(MouseButton::Left, true);
        app.focus_changed(false);
        app.focus_changed(true);
        app.click(MouseButton::Left, false);
        assert!(app.dialog.is_none());
        app.click(MouseButton::Left, true);
        app.click(MouseButton::Left, false);
        let dialog = app.dialog.as_ref().unwrap();
        assert!(!dialog.yes);
        assert!(matches!(&dialog.job, dialog::Job::Close(ids) if ids.len() == 2));
        app.dialog_key("escape", "");
        app.pointer = center(Hit::Close);
        app.click(MouseButton::Left, true);
        assert!(
            matches!(&app.dialog.as_ref().unwrap().job, dialog::Job::Close(ids) if ids.len() == 1)
        );
        app.dialog_key("escape", "");
    }
    assert_eq!(app.tabs.len(), 2);
}
