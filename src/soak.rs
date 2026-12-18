//! Numeric watermarks for the VM's fixed output workload. No periodic wakes.
use super::*;
use alacritty_terminal::grid::Dimensions;
use std::fmt::Write;

#[derive(Default)]
pub struct Soak {
    serial: usize,
    rows: usize,
    total: usize,
    title: usize,
    pub unexpected: bool,
}

impl Soak {
    // Sample the window as one unit after shared history eviction. Adding
    // independently timed per-tab peaks would overstate the actual total.
    pub fn observe(&mut self, tabs: &[Tab]) {
        let mut total = 0;
        for t in tabs {
            self.rows = self.rows.max(t.screen.term.history_size());
            self.title = self.title.max(t.title.len());
            self.unexpected |= t.paste.is_some() || t.io.is_none();
            total += t.budget.used;
        }
        self.total = self.total.max(total);
    }

    pub fn checkpoint(&mut self, tabs: &[Tab], active: usize, fonts: &Fonts, bytes: usize) {
        self.observe(tabs);
        self.serial += 1;
        let mut record = String::from("budget");
        for value in [
            self.serial,
            tabs.len(),
            active + 1,
            tabs.iter()
                .map(|t| t.screen.term.history_size())
                .min()
                .unwrap_or_default(),
            self.rows,
            tabs.iter().map(|t| t.budget.high).max().unwrap_or_default(),
            self.total,
            fonts.used,
            fonts.high,
            fonts.high_entries,
            fonts.evictions,
            tabs.iter()
                .map(|t| t.screen.control_high)
                .max()
                .unwrap_or_default(),
            self.title,
            tabs.iter()
                .map(|t| t.screen.links.high)
                .max()
                .unwrap_or_default(),
            tabs.iter()
                .map(|t| t.screen.links.high_entries)
                .max()
                .unwrap_or_default(),
            bytes,
            usize::from(self.unexpected),
        ] {
            write!(record, " {value}").unwrap();
        }
        for t in tabs {
            if let Some(io) = &t.io {
                write!(record, " {} {}", io.output.stats().1, io.input.stats().1).unwrap();
            }
        }
        println!("{record}");
    }
}
