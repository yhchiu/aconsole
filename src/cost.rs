//! Diagnostic counters. The synthetic producer ends every 64-column line
//! with its sequence number. Validate the resulting terminal rows, not reads.
use super::*;
use alacritty_terminal::{
    grid::Dimensions,
    index::{Column, Line},
};

pub struct Cost {
    mode: String,
    due: Instant,
    frames: u64,
    wakes: u64,
    last: usize,
    gaps: usize,
}

impl Cost {
    pub fn new() -> Option<Self> {
        let mode = std::env::var("ACONSOLE_COST").ok()?;
        Some(Self {
            mode,
            due: Instant::now() + Duration::from_secs(1),
            frames: 0,
            wakes: 0,
            last: 0,
            gaps: 0,
        })
    }

    fn observe(&mut self, screen: &Screen) {
        let grid = screen.term.grid();
        if grid.columns() < 64 {
            return;
        }
        let mut newer = None;
        let mut latest = self.last;
        for i in (-(grid.history_size() as i32)..grid.screen_lines() as i32).rev() {
            let row = &grid[Line(i)];
            if row[Column(0)].c != '#' || row[Column(63)].c != '!' {
                continue;
            }
            let Some(n) = (55..63).try_fold(0usize, |n, j| {
                row[Column(j)]
                    .c
                    .to_digit(10)
                    .map(|digit| n * 10 + digit as usize)
            }) else {
                continue;
            };
            if n <= self.last {
                break;
            }
            if let Some(next) = newer {
                if n + 1 != next {
                    self.gaps += 1;
                }
            } else {
                latest = n;
            }
            newer = Some(n);
        }
        if newer.is_some_and(|n| n != self.last + 1) {
            self.gaps += 1;
        }
        self.last = latest;
    }

    pub fn submitted(&mut self) {
        self.frames += 1;
    }
    pub fn frozen(&self) -> bool {
        self.mode == "static" && self.last > 100
    }
    pub fn parse_only(&self) -> bool {
        self.mode == "parse" && self.last > 100
    }
}

impl App {
    pub fn observe_cost(&mut self) {
        if let Some(c) = &mut self.cost {
            c.wakes += 1;
            if let Some(t) = self.tabs.last() {
                c.observe(&t.screen);
            }
        }
    }
    pub fn report_cost(&mut self, next: &mut Option<Instant>) {
        if let Some(c) = &mut self.cost {
            let now = Instant::now();
            if now >= c.due
                && let Some(t) = self.tabs.last()
                && let Some(io) = &t.io
            {
                let (pending, peak) = io.output.stats();
                let history = t.screen.term.grid().history_size();
                println!(
                    "cost {} {} {} {pending} {peak} {history} {} {} {}",
                    c.last,
                    c.frames,
                    c.wakes,
                    c.gaps,
                    self.fonts.used,
                    now.duration_since(c.due).as_millis()
                );
                c.due += Duration::from_secs(1);
            }
            *next = Some(next.map_or(c.due, |v| v.min(c.due)));
        }
    }
}

#[test]
fn sequence_uses_complete_grid_rows_across_split_reads() {
    let mut screen = Screen::new(Size(120, 40), 1000, String::new());
    let mut cost = Cost {
        mode: String::new(),
        due: Instant::now(),
        frames: 0,
        wakes: 0,
        last: 0,
        gaps: 0,
    };
    let row = |n| format!("#{}{n:08}!\r\n", "a".repeat(54));
    screen.feed(&row(1).as_bytes()[..62]);
    cost.observe(&screen);
    assert_eq!(cost.last, 0);
    screen.feed(&row(1).as_bytes()[62..]);
    screen.feed(row(2).as_bytes());
    cost.observe(&screen);
    cost.observe(&screen);
    assert_eq!((cost.last, cost.gaps), (2, 0));
    screen.feed(row(4).as_bytes());
    cost.observe(&screen);
    assert_eq!((cost.last, cost.gaps), (4, 1));
}
