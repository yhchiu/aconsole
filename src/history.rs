use crate::terminal::Screen;
use alacritty_terminal::{
    grid::Dimensions,
    index::Line,
    term::{TermMode, cell::Cell},
};
use std::collections::VecDeque;
struct Entry {
    tick: u64,
    bytes: usize,
    allocation: usize,
}
#[derive(Default)]
pub struct Budget {
    rows: VecDeque<Entry>,
    columns: usize,
    cap: usize,
    pub used: usize,
    pub high: usize,
    pub evicted: usize,
}
pub fn title(t: &str) -> String {
    t[..t.floor_char_boundary(1024)].to_string()
}
impl Budget {
    pub fn sync(&mut self, s: &mut Screen, tick: u64, limit: usize, lines: usize) {
        if s.term.mode().contains(TermMode::ALT_SCREEN) {
            return;
        }
        let grid = s.term.grid_mut();
        let base = grid.columns() * size_of::<Cell>() + 64;
        let cap = lines.min(limit / base);
        self.cap = cap;
        let shrinking = grid.history_size() > cap;
        grid.update_history(cap);
        let n = grid.history_size();
        // The grid rotates row allocations in place. Compare the oldest allocation
        // to detect replacement even when the number of rows stays constant.
        if self.columns != grid.columns() || n == 0 || n < self.rows.len() {
            self.columns = grid.columns();
            self.rows.clear();
            self.used = 0;
        } else {
            let oldest = grid[grid.topmost_line()][..].as_ptr() as usize;
            while self.rows.front().is_some_and(|r| r.allocation != oldest) {
                self.pop();
            }
        }
        for i in self.rows.len()..n {
            let row = &grid[Line(i as i32 - n as i32)];
            let cost = base
                + row[..]
                    .iter()
                    .filter(|c| c.extra.is_some())
                    .map(|c| {
                        128 + c.zerowidth().map_or(0, |z| z.len().max(4) * 8)
                            + c.hyperlink().map_or(0, |l| l.uri().len() + l.id().len())
                    })
                    .sum::<usize>();
            self.rows.push_back(Entry {
                tick,
                bytes: cost,
                allocation: row[..].as_ptr() as usize,
            });
            self.used += cost;
        }
        while self.used > limit {
            self.pop();
        }
        if shrinking {
            s.discard_evicted_selection();
        }
        self.apply(s);
        self.high = self.high.max(self.used);
    }
    fn pop(&mut self) {
        if let Some(row) = self.rows.pop_front() {
            self.used -= row.bytes;
            self.evicted += 1
        }
    }
    fn apply(&self, s: &mut Screen) {
        if s.term.grid().history_size() > self.rows.len() {
            let grid = s.term.grid_mut();
            grid.update_history(self.rows.len());
            grid.truncate();
            grid.update_history(self.cap);
            if s.term.selection.is_some() {
                s.discard_evicted_selection();
            }
        }
    }
    pub fn clear(&mut self, s: &mut Screen) {
        self.rows.clear();
        self.used = 0;
        s.with_primary(|s| self.apply(s));
    }
}
pub fn shared(mut tabs: Vec<(&mut Budget, &mut Screen)>, limit: usize) {
    let mut total: usize = tabs.iter().map(|(b, _)| b.used).sum();
    if total <= limit {
        return;
    }
    let mut changed = vec![false; tabs.len()];
    while total > limit {
        let Some((i, (budget, _))) = tabs
            .iter_mut()
            .enumerate()
            .filter(|(_, (b, _))| !b.rows.is_empty())
            .min_by_key(|(_, (b, _))| b.rows[0].tick)
        else {
            break;
        };
        total -= budget.rows[0].bytes;
        budget.pop();
        changed[i] = true;
    }
    for ((budget, s), changed) in tabs.into_iter().zip(changed) {
        if changed {
            s.with_primary(|s| budget.apply(s))
        }
    }
}
#[test]
fn eviction() {
    use crate::Size;
    let mut a = Screen::new(Size(10, 2), 10, String::new());
    let mut b = Screen::new(Size(10, 2), 10, String::new());
    let (mut x, mut y) = (Budget::default(), Budget::default());
    for (i, (s, budget)) in [(&mut a, &mut x), (&mut b, &mut y)].into_iter().enumerate() {
        s.feed("字\u{301}\r\nB\r\nC".as_bytes());
        budget.sync(s, i as u64, 4096, 10)
    }
    let limit = y.used;
    shared(vec![(&mut x, &mut a), (&mut y, &mut b)], limit);
    assert_eq!(x.evicted, 1);
    assert_eq!(y.high, limit);
    assert_eq!(a.term.grid().history_size(), 0);
    assert_eq!(title(&"字".repeat(500)).len(), 1023);
}
#[test]
fn rotated_rows() {
    let mut s = Screen::new(crate::Size(6, 2), 2, String::new());
    let mut b = Budget::default();
    s.feed(b"a\r\nb\r\nc\r\nd");
    b.sync(&mut s, 1, 4096, 2);
    let before = b.used;
    s.feed("\r\n字\u{301}\r\ne\r\nf".as_bytes());
    b.sync(&mut s, 2, 4096, 2);
    assert!(b.used > before);
    assert_eq!(b.evicted, 2);
    s.feed(b"\x1b[?1049h");
    shared(vec![(&mut b, &mut s)], 0);
    assert_eq!(b.used, 0);
    s.feed(b"\x1b[?1049l");
    assert_eq!(s.term.history_size(), 0);
}
