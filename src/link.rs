use super::*;
use alacritty_terminal::{
    grid::Dimensions,
    index::{Column, Line, Point},
    term::cell::LineLength,
};
fn web(s: &str) -> Option<String> {
    let u = url::Url::parse(s).ok()?;
    (matches!(u.scheme(), "http" | "https")
        && u.host().is_some()
        && !s.chars().any(char::is_control))
    .then(|| u.to_string())
}
pub fn target(s: &Screen, p: Point) -> Option<String> {
    let g = s.term.grid();
    if let Some(link) = g[p].hyperlink() {
        return web(s.links.get(link.uri())?);
    }
    let mut text = String::new();
    let mut at = None;
    let lines = (8192 / g.columns() + 1) as i32;
    let mut first = p.line.0;
    while first > g.topmost_line().0
        && first > p.line.0 - lines
        && g[Line(first - 1)][g.last_column()]
            .flags
            .contains(Flags::WRAPLINE)
    {
        first -= 1
    }
    for y in first..=g.bottommost_line().0.min(p.line.0 + lines) {
        let r = &g[Line(y)];
        for x in 0..r.line_length().0 {
            if Point::new(Line(y), Column(x)) == p {
                at = Some(text.len())
            }
            if !r[Column(x)].flags.contains(Flags::WIDE_CHAR_SPACER) {
                text.push(r[Column(x)].c)
            }
        }
        if !r[g.last_column()].flags.contains(Flags::WRAPLINE) {
            break;
        }
    }
    let at = at?;
    static URL: std::sync::LazyLock<regex::Regex> =
        std::sync::LazyLock::new(|| regex::Regex::new(r#"(?i)https?://[^\s<>"']+"#).unwrap());
    let m = URL.find_iter(&text).find(|m| m.range().contains(&at))?;
    web(m.as_str().trim_end_matches(['.', ',', ')', ']']))
}
#[test]
fn links() {
    let mut s = Screen::new(Size(10, 8), 0, String::new());
    s.feed(b"https://a.example/xyz\r\n\x1b]8;;https://b.example\x07test\x1b]8;;\x07");
    assert_eq!(
        target(&s, Point::new(Line(1), Column(3))).unwrap(),
        "https://a.example/xyz"
    );
    assert_eq!(
        target(&s, Point::new(Line(3), Column(1))).unwrap(),
        "https://b.example/"
    );
    assert_eq!(web("file:///tmp"), None);
}
