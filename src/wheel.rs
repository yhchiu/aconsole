//! Scroll distances belong to one recipient and one unit at a time.
use super::*;
use alacritty_terminal::grid::Dimensions;
use winit::event::MouseScrollDelta;

#[derive(Default)]
pub struct Wheel {
    pending: f64,
    unit: Option<Unit>,
}

#[derive(PartialEq, Clone, Copy)]
enum Unit {
    Lines(i32),
    Pixels(u32),
    ReportLines,
    ReportPixels(u32),
}

impl Wheel {
    // Keep signed fractions and count pixels before dividing. A series
    // of single-pixel events must reach a row at exactly one cell height.
    fn steps(&mut self, amount: f64, unit: Unit) -> i32 {
        if self.unit != Some(unit) {
            self.pending = 0.;
            self.unit = Some(unit);
        }
        let (delta, step) = match unit {
            Unit::Lines(lines) => (amount * f64::from(lines), 1.),
            Unit::ReportLines => (amount, 1.),
            Unit::Pixels(h) | Unit::ReportPixels(h) => (amount, f64::from(h.max(1))),
        };
        let total = self.pending + delta;
        let whole = (total / step).trunc();
        self.pending = total % step;
        whole as i32
    }
}

impl App {
    pub fn wheel(&mut self, delta: MouseScrollDelta) {
        let (y, pixels) = match delta {
            MouseScrollDelta::LineDelta(_, y) => (f64::from(y), false),
            MouseScrollDelta::PixelDelta(p) => (p.y, true),
        };
        if !y.is_finite() || y == 0. {
            return;
        }
        let mode = *self.active().screen.term.mode();
        let up = y > 0.;
        if self.dialog.is_some() {
            self.wheel = Wheel::default();
        } else if self.list.is_some() {
            self.wheel = Wheel::default();
            self.step_list(if up { -1 } else { 1 });
        } else if self.menu.is_some() {
            self.wheel = Wheel::default();
            self.navigate(if up { "up" } else { "down" });
        } else if self.bar().area.contains(self.pointer) {
            self.wheel = Wheel::default();
            self.scroll_tabs(if up { -1 } else { 1 });
        } else if input::zoom(mode, self.mods) {
            self.wheel = Wheel::default();
            self.act(if up { "zoom_in" } else { "zoom_out" });
        } else if mode.intersects(TermMode::MOUSE_MODE) && !self.mods.shift_key() {
            let unit = if pixels {
                Unit::ReportPixels(self.cell.1)
            } else {
                Unit::ReportLines
            };
            let n = self.wheel.steps(y, unit);
            let sgr = mode.contains(TermMode::SGR_MOUSE);
            // Mouse protocols carry one detent per report. A signed Win32
            // wheel delta contains at most 273 full 120-unit detents.
            for _ in 0..n.unsigned_abs().min(274) {
                if !self.mouse(if up { 64 } else { 65 }, false, sgr) {
                    break;
                }
            }
        } else {
            let unit = if pixels {
                Unit::Pixels(self.cell.1)
            } else {
                Unit::Lines(self.c.scrolling.wheel_lines)
            };
            let n = self.wheel.steps(y, unit);
            let grid = self.active().screen.term.grid();
            let remaining = if up {
                grid.history_size() - grid.display_offset()
            } else {
                grid.display_offset()
            };
            if n.unsigned_abs() as usize >= remaining {
                self.wheel.pending = 0.;
            }
            let distance = (n.unsigned_abs() as usize).min(remaining);
            if distance != 0 {
                self.scroll(if up {
                    distance as i32
                } else {
                    -(distance as i32)
                });
            }
        }
    }
}

#[test]
fn signed_remainders_stay_with_their_unit_and_recipient() {
    let mut w = Wheel::default();
    let lines = Unit::Lines(3);
    assert_eq!(w.steps(3., lines), 9);
    assert_eq!(w.steps(-0.5, lines), -1);
    assert_eq!(w.steps(0.25, lines), 0);
    assert_eq!(w.steps(0.25, lines), 1);
    assert_eq!(w.steps(-0.25, lines), 0);
    assert_eq!(w.steps(-0.5, Unit::ReportLines), 0);
    assert_eq!(w.steps(-0.5, Unit::ReportLines), -1);
    for h in [17, 22, 26] {
        for _ in 1..h {
            assert_eq!(w.steps(1., Unit::Pixels(h)), 0);
        }
        assert_eq!(w.steps(1., Unit::Pixels(h)), 1);
        assert_eq!(w.steps(-2.5 * f64::from(h), Unit::Pixels(h)), -2);
        assert_eq!(w.steps(-0.5 * f64::from(h), Unit::ReportPixels(h)), 0);
    }
    assert_eq!(w.steps(1., Unit::Lines(5)), 5);
    assert_eq!(w.steps(0.1, Unit::Lines(5)), 0);
    assert_eq!(w.steps(0.1, Unit::Lines(7)), 0);
}

#[cfg(all(test, target_os = "linux"))]
#[test]
fn local_scroll_uses_actual_distance_without_carry_at_limits_or_across_tabs() {
    use MouseScrollDelta::{LineDelta, PixelDelta};
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::fixture(dir.path().join("config.toml"), "exec cat");
    let (x, y, _, _) = app.margins();
    app.pointer = (x + 4, y + 4);
    app.tab().screen.feed(&[b'\n'; 64]);
    let offset = |app: &App| app.active().screen.term.grid().display_offset();
    app.dirty = false;
    for d in [0., f32::NAN, f32::INFINITY, -f32::MAX, -0.25, 0.25] {
        app.wheel(LineDelta(0., d));
        assert_eq!(offset(&app), 0);
        assert!(!app.dirty);
    }
    app.wheel(LineDelta(0., 0.25));
    assert_eq!(offset(&app), 1);
    app.wheel(LineDelta(0., f32::MAX));
    assert_eq!(offset(&app), 41);
    app.wheel(LineDelta(0., -3.));
    assert_eq!(offset(&app), 32);
    for _ in 0..3 {
        app.wheel(LineDelta(0., 1.));
    }
    assert_eq!(offset(&app), 41);
    app.c.scrolling.wheel_lines = i32::MAX;
    app.wheel(LineDelta(0., -2.));
    assert_eq!(offset(&app), 0);
    app.wheel(LineDelta(0., 1.));
    assert_eq!(offset(&app), 41);
    app.c.scrolling.wheel_lines = 5;
    app.wheel(LineDelta(0., -2.));
    assert_eq!(offset(&app), 31);
    let dy = f64::from(app.cell.1);
    app.wheel(PixelDelta(PhysicalPosition::new(0., dy * 2.5)));
    assert_eq!(offset(&app), 33);
    let other = Tab::spawn(
        &app.c,
        app.size,
        app.wake.clone(),
        String::new(),
        portable_pty::CommandBuilder::new("cat"),
    );
    app.tabs.push(other);
    app.activate(1);
    app.activate(0);
    app.wheel(PixelDelta(PhysicalPosition::new(0., dy / 2.)));
    assert_eq!(offset(&app), 33);
    app.wheel(PixelDelta(PhysicalPosition::new(0., dy / 2.)));
    assert_eq!(offset(&app), 34);
}
