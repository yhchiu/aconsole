//! The VM driver sends one key at a time. Its foreground helper writes a
//! numbered line without a trailing newline. Check the rendered terminal,
//! since a PTY read may contain partial replies, control sequences or noise.
use aconsole::terminal::Screen;
use alacritty_terminal::index::Column;
use std::time::{Duration, Instant};

#[derive(Default)]
pub struct Sequence {
    next: u64,
    pending: Option<Pending>,
}
struct Pending {
    tab: u64,
    start: Instant,
    marker: Option<String>,
}

impl Sequence {
    pub fn begin(&mut self, tab: u64, menu: bool) {
        if self.pending.is_some() {
            self.cancel();
            return;
        }
        self.pending = Some(Pending {
            tab,
            start: Instant::now(),
            marker: (!menu).then(|| {
                self.next += 1;
                format!("LAB{:08}!", self.next)
            }),
        });
    }
    pub fn cancel(&mut self) {
        if self.pending.take().is_some() {
            println!("sample_invalid");
        }
    }
    pub fn submitted(&mut self, tab: u64, screen: &Screen, menu: bool) -> Option<Duration> {
        let pending = self.pending.as_ref()?;
        let elapsed = pending.start.elapsed();
        if pending.tab != tab || elapsed >= Duration::from_secs(5) {
            self.cancel();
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
        seq.cancel();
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
}
