//! Native move and resize gestures for terminals without window decorations.
use super::*;
use bar::Hit;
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
    cursor: Option<ResizeDirection>,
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
    pub fn frameless(&self) -> bool {
        self.c.window.hide_title_bar
            && self
                .window
                .as_ref()
                .is_none_or(|w| w.fullscreen().is_none())
    }

    fn resize_edge(&self) -> Option<ResizeDirection> {
        if self.frame.maximized || !self.frameless() {
            return None;
        }
        let direction = edge(self.extent, self.pointer, self.px(4.).max(1))?;
        if direction == ResizeDirection::East
            && self.track().is_some_and(|r| r.contains(self.pointer))
        {
            return None;
        }
        Some(direction)
    }

    fn set_resize_cursor(&mut self, edge: Option<ResizeDirection>) {
        if self.frame.cursor != edge {
            self.frame.cursor = edge;
            if let Some(w) = &self.window {
                w.set_cursor(edge.map(CursorIcon::from).unwrap_or_default());
            }
        }
    }

    pub fn resize_cursor(&mut self) -> bool {
        let edge = self.resize_edge();
        self.set_resize_cursor(edge);
        if edge.is_some() {
            self.dirty |= self.hover_hit.take().is_some();
            self.dirty |= self.hover.take().is_some();
        }
        edge.is_some()
    }

    pub fn cancel_frame_input(&mut self) {
        self.frame.last_click = None;
        self.frame.pressed = None;
        self.set_resize_cursor(None);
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
        if self.menu.is_none() && self.dialog.is_none() && self.frameless() {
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
fn frame_gestures_respect_scale_scrollbar_and_tab_actions() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::fixture(dir.path().join("config.toml"), "exec cat");
    app.extent = PhysicalSize::new(1640, 1044);
    app.pointer = (6, 20);
    assert!(!app.resize_cursor());
    app.c.window.hide_title_bar = true;
    assert!(!app.resize_cursor());
    app.scale(2.);
    app.resize();
    assert!(app.resize_cursor());
    app.frame.maximized = true;
    assert!(!app.resize_cursor());
    app.frame.maximized = false;
    app.c.scrolling.show_scrollbar = "always".into();
    let bar::Rect(x, y, w, _) = app.track().unwrap();
    app.pointer = (x + w - 1, y + 20);
    assert!(!app.resize_cursor());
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
    assert!(app.drag.is_none() && !app.selecting);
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
