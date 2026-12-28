use alacritty_terminal::grid::Dimensions;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Size(pub usize, pub usize);
impl Dimensions for Size {
    fn total_lines(&self) -> usize {
        self.1
    }
    fn screen_lines(&self) -> usize {
        self.1
    }
    fn columns(&self) -> usize {
        self.0
    }
}

#[test]
fn replay() {
    use alacritty_terminal::{Term, event::VoidListener, index::Line, vte::ansi::Processor};
    let sequence = "\x1b[31m中文\x1b[3;4Hz\x1b[?1049h替代\x1b[?1049l!".as_bytes();
    let run = |step| {
        let mut t = Term::new(Default::default(), &Size(80, 24), VoidListener);
        let mut p: Processor = Processor::new();
        for part in sequence.chunks(step) {
            p.advance(&mut t, part);
        }
        assert_eq!(
            t.grid()[Line(0)][alacritty_terminal::index::Column(0)].c,
            '中'
        );
        (t.grid().cursor.point, t.grid().clone())
    };
    assert_eq!(run(1), run(100));
}
pub mod action;
pub mod config;
pub mod draft;
pub mod history;
pub mod lang;
pub mod launch;
pub mod pipe;
pub mod scheme;
pub mod session;
pub mod snippets;
pub mod terminal;
