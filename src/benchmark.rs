//! The VM driver sends one key at a time. Its foreground helper writes a
//! numbered line without a trailing newline. Check the rendered terminal,
//! since a PTY read may contain partial replies, control sequences or noise.
use aconsole::terminal::Screen;
use alacritty_terminal::index::Column;
use std::time::{Duration, Instant};

#[derive(Default)]
pub struct Sequence {
    next: u64,
    pub ordinal: u64,
    pub received: Option<Instant>,
    pending: Option<Pending>,
    pub trace: Option<Trace>,
    pub menus: Option<MenuFrames>,
}
struct Pending {
    tab: u64,
    start: Instant,
    marker: Option<String>,
}

impl Sequence {
    pub fn begin(&mut self, tab: u64, menu: bool) {
        if self.pending.is_some() {
            self.cancel("overlap");
            return;
        }
        self.ordinal += 1;
        if let Some(trace) = &mut self.trace {
            trace.reset(self.received.unwrap_or_else(Instant::now), menu);
        }
        self.pending = Some(Pending {
            tab,
            start: self.received.take().unwrap_or_else(Instant::now),
            marker: (!menu).then(|| {
                self.next += 1;
                format!("LAB{:08}!", self.next)
            }),
        });
    }
    pub fn cancel(&mut self, reason: &'static str) {
        if self.pending.take().is_some() {
            println!("sample_invalid {reason}");
        }
    }
    pub fn submitted(&mut self, tab: u64, screen: &Screen, menu: bool) -> Option<Duration> {
        let pending = self.pending.as_ref()?;
        let elapsed = pending.start.elapsed();
        if pending.tab != tab {
            self.cancel("tab_change");
            return None;
        }
        if elapsed >= Duration::from_secs(5) {
            self.cancel("timeout");
            return None;
        }
        if let Some(marker) = &pending.marker {
            let grid = screen.term.grid();
            let p = grid.cursor.point;
            if menu
                || grid.display_offset() != 0
                || p.column.0 != marker.len()
                || !marker
                    .chars()
                    .enumerate()
                    .all(|(i, c)| grid[p.line][Column(i)].c == c)
            {
                return None;
            }
        } else if !menu {
            return None;
        }
        self.pending = None;
        Some(elapsed)
    }
}

/// Fixed-size, opt-in diagnostics for a single outstanding foreground key.
/// All times share the GUI clock. Queue and frame counts are process lifetime
/// peaks and totals, never part of the latency acceptance protocol.
#[derive(Default)]
pub struct Trace {
    start: Option<Instant>,
    menu: bool,
    pub dispatch: Option<Instant>,
    pub consuming: Option<Instant>,
    pub parsed: Option<Instant>,
    pub requested: Option<Instant>,
    pub painting: Option<Instant>,
    pub painted: Option<Instant>,
    pub acquired: Option<Instant>,
    pub wakes: u64,
    pub frames: u64,
}

impl Trace {
    fn reset(&mut self, start: Instant, menu: bool) {
        *self = Self {
            start: Some(start),
            menu,
            wakes: self.wakes,
            frames: self.frames,
            dispatch: Some(Instant::now()),
            ..Self::default()
        };
    }

    pub fn record(&self, io: &aconsole::session::Session) -> String {
        use std::fmt::Write;
        let mut result = String::new();
        let (queued, written) = io.input.timestamps();
        let read = io.output.timestamps().0;
        let start = self.start.unwrap();
        for stamp in [
            self.dispatch,
            queued,
            written,
            read,
            self.consuming,
            self.parsed,
            self.requested,
            self.painting,
            self.painted,
            self.acquired,
        ] {
            let time = stamp
                .and_then(|s| s.checked_duration_since(start))
                .map_or(0, |t| t.as_micros());
            write!(result, " {time}").unwrap();
        }
        write!(
            result,
            " {} {} {} {} {}",
            self.wakes,
            self.frames,
            io.input.stats().1,
            io.output.stats().1,
            u8::from(self.menu)
        )
        .unwrap();
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aconsole::Size;
    #[test]
    fn only_a_complete_matching_frame_can_finish_once() {
        let mut s = Screen::new(Size(80, 24), 100, String::new());
        let mut seq = Sequence::default();
        seq.begin(2, false);
        s.feed(b"unrelated\r\nLAB000");
        assert_eq!(seq.submitted(2, &s, false), None);
        s.feed(b"00001!");
        assert!(seq.submitted(2, &s, false).is_some());
        assert_eq!(seq.submitted(2, &s, false), None);
        seq.begin(2, false);
        assert_eq!(seq.submitted(2, &s, false), None);
        s.feed(b"\r\nLAB00000002!");
        assert_eq!(seq.submitted(3, &s, false), None);
        assert_eq!(seq.submitted(2, &s, false), None);
    }
    #[test]
    fn reject_interruption_overlap_and_late_frames() {
        let s = Screen::new(Size(80, 24), 100, String::new());
        let mut seq = Sequence::default();
        seq.begin(1, true);
        assert_eq!(seq.submitted(1, &s, false), None);
        seq.cancel("tab_change");
        assert_eq!(seq.submitted(1, &s, true), None);
        seq.begin(1, true);
        seq.begin(1, true);
        assert_eq!(seq.submitted(1, &s, true), None);
        seq.begin(1, true);
        seq.pending.as_mut().unwrap().start -= Duration::from_secs(6);
        assert_eq!(seq.submitted(1, &s, true), None);
        seq.begin(1, true);
        assert!(seq.submitted(1, &s, true).is_some());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_failed_surface_cannot_be_timed_on_the_retry() {
        use crate::{App, recovery::Fault};
        let dir = tempfile::tempdir().unwrap();
        let mut app = App::fixture(dir.path().join("test.toml"), "exec cat");
        app.bench = true;
        app.sequence = Some(Sequence::default());
        app.key("x", "x");
        assert!(app.sequence.as_ref().unwrap().pending.is_some());
        app.display_fault(Fault::Surface);
        let tab = &mut app.tabs[0];
        tab.screen.feed(b"\r\nLAB00000001!");
        let seq = app.sequence.as_mut().unwrap();
        assert!(seq.pending.is_none());
        assert!(seq.submitted(tab.id, &tab.screen, false).is_none());
    }
}

/// Count actual submissions, emitting only changes in menu or client size.
#[derive(Default)]
pub struct MenuFrames {
    frames: u64,
    last: Option<(usize, u32, u32)>,
}

impl MenuFrames {
    fn changed(&mut self, state: (usize, u32, u32)) -> bool {
        self.frames += 1;
        self.last.replace(state) != Some(state)
    }
}

impl super::App {
    pub fn menu_frame(&mut self) {
        let root = self.menu.as_ref().map_or(99, |m| m.root);
        let size = self.extent;
        let Some(counter) = self.sequence.as_mut().and_then(|s| s.menus.as_mut()) else {
            return;
        };
        if !counter.changed((root, size.width, size.height)) {
            return;
        }
        let frame = counter.frames;
        let bar = self.bar();
        let center = |hit| {
            bar.slots
                .iter()
                .find(|(h, _)| *h == hit)
                .map_or((0, 0), |(_, r)| (r.0 + r.2 / 2, r.1 + r.3 / 2))
        };
        let (x, y) = center(super::bar::Hit::New);
        let (a, b) = center(super::bar::Hit::Tab(0));
        let bytes = self.gpu.as_ref().map_or(0, |g| g.frame().len());
        #[cfg(any(windows, target_os = "linux"))]
        let bytes = match &self.software {
            super::software::Software::Canvas(buf, _) => buf.capacity(),
            _ => bytes,
        };
        println!(
            "menu_state {frame} {root} {} {} {} {} {bytes} {} {x} {y} {a} {b}",
            self.size.0, self.size.1, size.width, size.height, self.fonts.used
        );
    }
}

#[test]
fn idle_menu_frames_are_counted_without_repeating_reports() {
    let mut trace = MenuFrames::default();
    assert!(trace.changed((99, 120, 40)));
    assert!(trace.changed((11, 120, 40)));
    assert!(!trace.changed((11, 120, 40)));
    assert!(trace.changed((99, 120, 40)));
    assert_eq!(trace.frames, 4);
    assert!(trace.changed((99, 120, 42)));
}
