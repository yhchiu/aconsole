use super::*;
use serde::{Deserialize, Serialize};
use winit::window::Fullscreen;
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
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
        let screen = screens
            .iter()
            .find(|m| match (m.pos, self.pos) {
                (Some((x, y)), Some((a, b))) => {
                    (0..m.width as i64).contains(&(a as i64 - x as i64))
                        && (0..m.height as i64).contains(&(b as i64 - y as i64))
                }
                _ => false,
            })
            .unwrap_or(first);
        let scale = screen.dpi / self.dpi;
        self.width = ((self.width as f64 * scale).round() as u32)
            .max(160)
            .min(screen.width);
        self.height = ((self.height as f64 * scale).round() as u32)
            .max(100)
            .min(screen.height.saturating_sub(48).max(1));
        self.dpi = screen.dpi;
        if let (Some((x, y)), Some((a, b))) = (screen.pos, self.pos) {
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
    fn restore(self, w: &Window) {
        let screens: Vec<_> = w
            .available_monitors()
            .map(|m| Self {
                pos: Some(m.position().into()),
                width: m.size().width,
                height: m.size().height,
                dpi: m.scale_factor(),
            })
            .collect();
        let g = self.clamp(&screens);
        if let Some((x, y)) = g.pos {
            w.set_outer_position(PhysicalPosition::new(x, y))
        }
        let _ = w.request_inner_size(PhysicalSize::new(g.width, g.height));
    }
}
impl App {
    pub fn toggle_fullscreen(&mut self) {
        let Some(w) = &self.window else { return };
        if w.fullscreen().is_some() {
            w.set_fullscreen(None);
            if let Some(g) = self.normal {
                g.restore(w)
            }
        } else {
            self.normal = Some(Geometry::capture(w));
            w.set_fullscreen(Some(Fullscreen::Borderless(w.current_monitor())))
        }
    }
    pub fn remember(&mut self) {
        if let Some(w) = &self.window
            && w.fullscreen().is_none()
            && !w.is_maximized()
            && w.is_minimized() != Some(true)
        {
            let g = Geometry::capture(w);
            if g.width != 0 && g.height != 0 {
                self.normal = Some(g)
            }
        }
    }
    fn state_file(&self) -> PathBuf {
        self.path.with_file_name("aconsole-window.toml")
    }
    pub fn restore(&self, w: &Window) {
        if self.c.window.remember
            && let Ok(text) = std::fs::read_to_string(self.state_file())
            && let Ok(g) = toml::from_str::<Geometry>(&text)
            && g.dpi.is_finite()
            && g.dpi > 0.
            && g.width > 0
            && g.height > 0
        {
            g.restore(w);
        }
    }
    pub fn save_window(&self) {
        let path = self.state_file();
        if self.c.window.remember
            && path != self.path
            && can_save(&path)
            && let Some(g) = self.normal
            && let Ok(text) = toml::to_string(&g)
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
    assert_eq!(toml::from_str::<Geometry>(&text).unwrap(), g);
    assert_eq!(text.lines().count(), 4);
}
fn can_save(path: &std::path::Path) -> bool {
    match std::fs::symlink_metadata(path) {
        Ok(meta) => {
            meta.file_type().is_file()
                && std::fs::read_to_string(path)
                    .is_ok_and(|s| toml::from_str::<Geometry>(&s).is_ok())
        }
        Err(e) => e.kind() == std::io::ErrorKind::NotFound,
    }
}
#[test]
fn unrelated_file() {
    assert!(!can_save(std::path::Path::new("examples/aconsole.toml")));
}
