use crate::terminal::Screen;
use alacritty_terminal::{
    grid::Dimensions,
    index::Line,
    term::{TermMode, cell::Cell},
};
use std::collections::VecDeque;
#[derive(Default)]
pub struct Budget {
    rows: VecDeque<(u64, usize)>,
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
        grid.update_history(cap);
        let n = grid.history_size();
        if self.rows.len() > n || self.rows.back().is_some_and(|(_, cost)| *cost < base) {
            self.rows.clear();
            self.used = 0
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
            self.rows.push_back((tick, cost));
            self.used += cost;
        }
        self.trim(s, limit);
        self.high = self.high.max(self.used);
    }
    fn trim(&mut self, s: &mut Screen, limit: usize) {
        let grid = s.term.grid_mut();
        while self.used > limit {
            let Some((_, cost)) = self.rows.pop_front() else {
                break;
            };
            self.used -= cost;
            self.evicted += 1;
        }
        if grid.history_size() > self.rows.len() {
            grid.update_history(self.rows.len());
            grid.truncate();
            s.term.selection = None;
        }
    }
}
pub fn shared(mut tabs: Vec<(&mut Budget, &mut Screen)>, limit: usize) {
    let mut total: usize = tabs.iter().map(|(b, _)| b.used).sum();
    while total > limit {
        let Some((b, s)) = tabs
            .iter_mut()
            .filter(|(b, s)| !b.rows.is_empty() && !s.term.mode().contains(TermMode::ALT_SCREEN))
            .min_by_key(|(b, _)| b.rows[0].0)
        else {
            break;
        };
        let old = b.used;
        b.trim(s, old.saturating_sub((total - limit).min(b.rows[0].1)));
        total -= old - b.used;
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
