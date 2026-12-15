use super::*;
use alacritty_terminal::{
    index::{Column, Line, Point, Side},
    selection::{Selection, SelectionRange, SelectionType},
};
pub fn range(s: &Screen) -> Option<SelectionRange> {
    s.term.selection.as_ref()?.to_range(&s.term)
}
impl App {
    pub fn point(&self) -> Point {
        let (x, y) = self.coords();
        Point::new(
            Line(y as i32 - 1 - self.active().screen.term.grid().display_offset() as i32),
            Column(x as usize - 1),
        )
    }
    fn side(&self) -> Side {
        if self.pointer.0 % self.cell.0 < self.cell.0 / 2 {
            Side::Left
        } else {
            Side::Right
        }
    }
    pub fn select(&mut self) {
        let p = self.point();
        let count = if let Some((at, t, n)) = self.clicks
            && p == at
            && t.elapsed() < Duration::from_millis(450)
        {
            n % 3 + 1
        } else {
            1
        };
        self.clicks = Some((p, Instant::now(), count));
        let ty = match count {
            _ if self.mods.control_key() && self.mods.alt_key() => SelectionType::Block,
            2 => SelectionType::Semantic,
            3 => SelectionType::Lines,
            _ => SelectionType::Simple,
        };
        self.tab().screen.term.selection = Some(Selection::new(ty, p, self.side()));
        self.selecting = true;
        self.dirty = true;
    }
    pub fn extend(&mut self) {
        let (p, side) = (self.point(), self.side());
        if let Some(s) = &mut self.tab().screen.term.selection {
            s.update(p, side);
            self.dirty = true
        }
    }
}
#[test]
fn whole() {
    for w in [40, 80, 120] {
        let mut s = Screen::new(Size(w, 8), 100, String::new());
        s.feed(&[b'a'; 161]);
        let p = Point::new(Line(1), Column(0));
        s.term.selection = Some(Selection::new(SelectionType::Lines, p, Side::Left));
        let r = range(&s).unwrap();
        assert_eq!(r.start.line, Line(0));
        assert_eq!(r.end.line, Line(160 / w as i32));
    }
}
