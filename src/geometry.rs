use super::*;
use serde::{Deserialize, Serialize};
use winit::window::Fullscreen;

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct WindowState {
    #[serde(flatten)]
    normal: Geometry,
    #[serde(default)]
    maximized: bool,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub struct Geometry {
    pos: Option<(i32, i32)>,
    width: u32,
    height: u32,
    dpi: f64,
}
impl Geometry {
    fn capture(w: &Window) -> Self {
        let size = w.inner_size();
        Self {
            pos: w.outer_position().ok().map(|p| (p.x, p.y)),
            width: size.width,
            height: size.height,
            dpi: w.scale_factor(),
        }
    }
    fn clamp(mut self, screens: &[Self]) -> Self {
        let Some(first) = screens.first() else {
            return self;
        };
        let visible = screens.iter().find(|m| self.intersects(m));
        let screen = visible.unwrap_or(first);
        let scale = screen.dpi / self.dpi;
        self.width = ((self.width as f64 * scale).round() as u32)
            .max(160)
            .min(screen.width);
        self.height = ((self.height as f64 * scale).round() as u32)
            .max(100)
            .min(screen.height.saturating_sub(48).max(1));
        self.dpi = screen.dpi;
        if visible.is_none()
            && let (Some((x, y)), Some((a, b))) = (screen.pos, self.pos)
        {
            self.pos = Some((
                a.clamp(x, x.saturating_add((screen.width - self.width) as i32)),
                b.clamp(
                    y,
                    y.saturating_add(screen.height.saturating_sub(self.height + 48) as i32),
                ),
            ))
        }
        self
    }
    fn intersects(&self, other: &Self) -> bool {
        let (Some((x, y)), Some((a, b))) = (self.pos, other.pos) else {
            return false;
        };
        let dx = i64::from(a) - i64::from(x);
        let dy = i64::from(b) - i64::from(y);
        dx < i64::from(self.width)
            && dx > -i64::from(other.width)
            && dy < i64::from(self.height)
            && dy > -i64::from(other.height)
    }
    fn screens(w: &Window) -> Vec<Self> {
        w.available_monitors()
            .map(|m| Self {
                pos: Some(m.position().into()),
                width: m.size().width,
                height: m.size().height,
                dpi: m.scale_factor(),
            })
            .filter(|m| m.width != 0 && m.height != 0)
            .collect()
    }
    fn restore(self, w: &Window) {
        let g = self.clamp(&Self::screens(w));
        if let Some((x, y)) = g.pos
            && w.outer_position().is_ok()
        {
            w.set_outer_position(PhysicalPosition::new(x, y))
        }
        let _ = w.request_inner_size(PhysicalSize::new(g.width, g.height));
    }
}
impl App {
    pub fn toggle_fullscreen(&mut self) {
        self.cancel_frame_input();
        self.remember();
        let Some(w) = &self.window else { return };
        if w.fullscreen().is_some() {
            w.set_fullscreen(None);
            if self.frame.maximized {
                w.set_maximized(true);
            } else if let Some(g) = self.normal {
                g.restore(w)
            }
        } else {
            w.set_fullscreen(Some(Fullscreen::Borderless(w.current_monitor())))
        }
    }
    pub fn remember(&mut self) {
        if self.recovery_frame.is_none()
            && let Some(w) = &self.window
            && w.fullscreen().is_none()
        {
            // X11 queries the server for this. Reuse the result for painting
            // and edge hit testing until the next geometry or focus event.
            if w.is_maximized() {
                self.frame.maximized = true;
                return;
            }
            if w.is_minimized() == Some(true) {
                return;
            }
            self.frame.maximized = false;
            let g = Geometry::capture(w);
            if g.width != 0 && g.height != 0 {
                let mut normal = g;
                if g.pos.is_some() {
                    let pos = g.clamp(&Geometry::screens(w)).pos;
                    if pos != g.pos
                        && let Some((x, y)) = pos
                    {
                        w.set_outer_position(PhysicalPosition::new(x, y));
                        normal.pos = pos;
                    }
                }
                self.normal = Some(normal)
            }
        }
    }
    fn state_file(&self) -> PathBuf {
        self.path.with_file_name("aconsole-window.toml")
    }
    pub fn restore(&mut self, w: &Window, initial: PhysicalSize<u32>) {
        // A window manager may maximize even a brand-new window. Keep a
        // usable normal size until the first non-maximized resize arrives.
        self.normal = Some(Geometry {
            pos: None,
            width: initial.width,
            height: initial.height,
            dpi: w.scale_factor(),
        });
        if self.c.window.remember
            && let Ok(text) = std::fs::read_to_string(self.state_file())
            && let Ok(WindowState {
                normal: g,
                maximized,
            }) = toml::from_str(&text)
            && g.dpi.is_finite()
            && g.dpi > 0.
            && g.width > 0
            && g.height > 0
        {
            // Set the restore bounds before asking the desktop to maximize.
            g.restore(w);
            self.normal = Some(g);
            if maximized {
                w.set_maximized(true);
                self.frame.maximized = true;
            }
        }
    }
    pub fn save_window(&self) {
        let path = self.state_file();
        if self.c.window.remember
            && path != self.path
            && can_save(&path)
            && let Some(normal) = self.normal
            && let Ok(text) = toml::to_string(&WindowState {
                normal,
                maximized: self.frame.maximized,
            })
        {
            if let Some(p) = path.parent() {
                let _ = std::fs::create_dir_all(p);
            }
            let _ = std::fs::write(path, text);
        }
    }
}
#[test]
fn lost_monitor() {
    let saved = Geometry {
        pos: Some((3840, 500)),
        width: 1400,
        height: 1000,
        dpi: 2.,
    };
    let monitor = Geometry {
        pos: Some((0, 0)),
        width: 1024,
        height: 768,
        dpi: 1.,
    };
    let g = saved.clamp(&[monitor]);
    assert_eq!((g.width, g.height), (700, 500));
    assert_eq!(g.pos, Some((324, 220)));
    let text = toml::to_string(&g).unwrap();
    let legacy: WindowState = toml::from_str(&text).unwrap();
    assert_eq!(legacy.normal, g);
    assert!(!legacy.maximized);
}
fn can_save(path: &std::path::Path) -> bool {
    match std::fs::symlink_metadata(path) {
        Ok(meta) => {
            meta.file_type().is_file()
                && std::fs::read_to_string(path)
                    .is_ok_and(|s| toml::from_str::<WindowState>(&s).is_ok())
        }
        Err(e) => e.kind() == std::io::ErrorKind::NotFound,
    }
}
#[test]
fn unrelated_file() {
    assert!(!can_save(std::path::Path::new("examples/aconsole.toml")));
    let extra = "width=640\nheight=480\ndpi=1.0\nunrelated=true";
    assert!(toml::from_str::<WindowState>(extra).is_err());
}

#[cfg(target_os = "linux")]
#[test]
fn save_maximized_separately_from_normal_geometry_only_when_enabled() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::fixture(dir.path().join("test.toml"), "exec cat");
    let file = app.state_file();
    let normal = Geometry {
        pos: None,
        width: 720,
        height: 480,
        dpi: 1.25,
    };
    app.normal = Some(normal);
    app.frame.maximized = true;
    app.save_window();
    assert!(!file.exists());
    app.c.window.remember = true;
    for maximized in [true, false] {
        app.frame.maximized = maximized;
        app.save_window();
        let text = std::fs::read_to_string(&file).unwrap();
        let saved: WindowState = toml::from_str(&text).unwrap();
        assert_eq!(saved.normal, normal);
        assert_eq!(saved.maximized, maximized);
    }
}

#[test]
fn keep_visible_or_compositor_managed_positions() {
    let screen = Geometry {
        pos: Some((0, 0)),
        width: 1024,
        height: 768,
        dpi: 1.,
    };
    let other = Geometry {
        pos: Some((-1024, 0)),
        ..screen
    };
    let saved = Geometry {
        pos: Some((-650, 20)),
        width: 600,
        height: 420,
        ..screen
    };
    assert_eq!(saved.clamp(&[screen, other]), saved);
    assert_eq!(saved.clamp(&[screen]).pos, Some((0, 20)));
    for pos in [None, Some((-599, 20)), Some((1023, 20))] {
        let g = Geometry { pos, ..saved };
        assert_eq!(g.clamp(&[screen]), g);
        assert_eq!(g.clamp(&[]), g);
    }
}

#[cfg(target_os = "linux")]
#[test]
fn resize_batch_zero_and_dpi() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::fixture(dir.path().join("test.toml"), "exec cat");
    for width in 1..=1000 {
        app.pending = Some(PhysicalSize::new(width, 600));
    }
    app.resize();
    assert_eq!(app.extent.width, 1000);
    assert!(app.pending.is_none());
    let grid = app.size;
    let cell = app.cell;
    app.pending = Some(PhysicalSize::new(0, 600));
    assert!(!app.drawable());
    app.resize();
    assert_eq!(app.size, grid);
    app.pending = Some(PhysicalSize::new(1000, 600));
    app.scale(2.);
    app.resize();
    assert_eq!(app.extent.width, 1000);
    assert_ne!(app.size, grid);
    assert_ne!(app.cell, cell);
    let (x, y, _, _) = app.margins();
    app.pointer = (x + app.cell.0, y + app.cell.1);
    assert_eq!(app.coords(), (2, 2));
    app.scale(1.);
    app.resize();
    assert_eq!(app.size, grid);
    app.suspended = true;
    assert!(!app.drawable());
}
