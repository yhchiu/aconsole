//! `--explain-font`: which installed font draws each character of a text.
use super::*;
use aconsole::config::Font;
use alacritty_terminal::{
    event::VoidListener,
    grid::Dimensions,
    index::{Column, Line},
    term::{Config as TermConfig, Term},
    vte::ansi::Handler,
};
use std::{io::Write, path::Path};
use unicode_segmentation::UnicodeSegmentation;

/// One grapheme and how the terminal draws it.
struct Row {
    text: String,
    points: String,
    /// Every family in use, in drawing order.
    families: Vec<String>,
    missing: bool,
}

/// Split a grapheme the way the grid stores it: one text per cell, with the marks
/// of the cell. Joined emoji take several cells. Control characters take none.
fn cells_of(grapheme: &str) -> Vec<String> {
    let columns = 2 * grapheme.chars().count() + 2;
    let mut term = Term::new(TermConfig::default(), &Size(columns, 1), VoidListener);
    for c in grapheme.chars() {
        term.input(c);
    }
    let row = &term.grid()[Line(0)];
    (0..term.columns())
        .map(|column| &row[Column(column)])
        .filter(|cell| {
            !cell
                .flags
                .intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER)
                && (cell.c != ' ' || cell.zerowidth().is_some())
        })
        .map(|cell| {
            let marks = cell.zerowidth().unwrap_or_default();
            std::iter::once(&cell.c).chain(marks).collect()
        })
        .collect()
}

fn rows(fonts: &mut Fonts, font: &Font, text: &str) -> Vec<Row> {
    text.graphemes(true)
        .map(|grapheme| {
            let mut row = Row {
                text: printable(grapheme),
                points: (grapheme.chars())
                    .map(|c| format!("U+{:04X}", c as u32))
                    .collect::<Vec<_>>()
                    .join(" "),
                families: vec![],
                missing: false,
            };
            for cell in cells_of(grapheme) {
                for (family, found) in fonts.sources(font, &cell) {
                    row.missing |= !found;
                    if found && !row.families.contains(&family) {
                        row.families.push(family);
                    }
                }
            }
            row
        })
        .collect()
}

/// Nothing in the text may act on the terminal that shows the result.
fn printable(grapheme: &str) -> String {
    let mut shown = String::new();
    for c in grapheme.chars() {
        let hidden = shown.is_empty() && cells(c.encode_utf8(&mut [0; 4])) == 0;
        let direction = matches!(c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}');
        if c.is_control() || hidden || direction {
            shown.extend(c.escape_debug())
        } else {
            shown.push(c)
        }
    }
    shown
}

fn report(rows: &[Row], l: Lang) -> String {
    let widest = |width: fn(&Row) -> u32, limit| {
        rows.iter()
            .map(width)
            .filter(|w| *w <= limit)
            .max()
            .unwrap_or(0)
    };
    let (text, points) = (
        widest(|r| cells(&r.text), 12),
        widest(|r| cells(&r.points), 32),
    );
    let pad = |s: &str, width: u32| " ".repeat(width.saturating_sub(cells(s)) as usize);
    let mut out = String::new();
    for row in rows {
        let mut fonts = row.families.join(", ");
        if row.missing {
            let missing = l.tr("missing glyph", "缺字");
            fonts = if fonts.is_empty() {
                missing.into()
            } else {
                format!("{fonts}, {missing}")
            };
        } else if fonts.is_empty() {
            fonts = l.tr("not drawn", "不繪製").into();
        }
        let (a, b) = (pad(&row.text, text), pad(&row.points, points));
        out += &format!("{}{a}  {}{b}  {fonts}\n", row.text, row.points);
    }
    out
}

/// Print the fonts for `text` and return the exit code. Opens no window or session.
pub fn run(path: &Path, text: &str) -> i32 {
    cli::attach_parent_console();
    let system = sys_locale::get_locale().unwrap_or_default();
    let c = match Config::load(path) {
        Ok(c) => c,
        Err(e) => {
            // The terminal would start with safe defaults. That is not what was asked.
            let l = Lang::new("auto", &system);
            eprintln!("{} — {e}", l.tr("Invalid settings", "設定無效"));
            return 1;
        }
    };
    let l = Lang::new(&c.ui.language, &system);
    let rows = rows(&mut Fonts::default(), &c.font, text);
    // A reader such as `head` may leave early.
    let _ = std::io::stdout().write_all(report(&rows, l).as_bytes());
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn graphemes_split_like_terminal_cells() {
        for (grapheme, cells) in [
            ("A", &["A"][..]),
            ("繁", &["繁"]),
            ("e\u{301}", &["e\u{301}"]),
            ("❤\u{fe0f}", &["❤\u{fe0f}"]),
            ("👩\u{200d}💻", &["👩\u{200d}", "💻"]),
            // A lone mark goes on the blank before it.
            ("\u{301}", &[" \u{301}"]),
            (" ", &[]),
            ("\t", &[]),
            ("\u{1b}", &[]),
        ] {
            assert_eq!(cells_of(grapheme), cells, "{grapheme:?}");
        }
    }

    #[test]
    fn text_cannot_control_the_output() {
        for (text, shown) in [
            ("\u{1b}", "\\u{1b}"),
            ("\r\n", "\\r\\n"),
            ("\u{9b}", "\\u{9b}"),
            ("\u{202e}", "\\u{202e}"),
            ("\u{301}", "\\u{301}"),
            ("e\u{301}", "e\u{301}"),
            ("繁", "繁"),
        ] {
            assert_eq!(printable(text), shown);
        }
    }

    #[test]
    fn each_line_names_the_families_and_missing_glyphs() {
        let mut font = Config::safe().font;
        font.cjk_locale = "ja-JP".into();
        let mut fonts = Fonts::regional("en-US");
        // The fixed library has no Han characters.
        let found = rows(&mut fonts, &font, "A｛\t繁");
        assert!(found[3].missing);
        let text = report(&found, Lang(false));
        let lines: Vec<_> = text.lines().collect();
        assert_eq!(lines[0], "A   U+0041  JetBrains Mono NL");
        assert_eq!(lines[1], "｛  U+FF5B  Noto Sans CJK JP");
        assert_eq!(lines[2], "\\t  U+0009  not drawn");
        assert_eq!(lines[3], "繁  U+7E41  missing glyph");
        assert!(report(&found, Lang(true)).ends_with("缺字\n"));
        assert_eq!(report(&[], Lang(true)), "");
        // Every font of a joined text is listed once.
        let mixed = Row {
            families: vec!["One".into(), "Two".into()],
            ..rows(&mut fonts, &font, "A").remove(0)
        };
        assert!(report(&[mixed], Lang(false)).ends_with("  One, Two\n"));
    }

    #[test]
    fn rules_for_code_points_show_in_the_answer() {
        let toml = "[font.codepoint_map]\n'U+42'='Noto Sans CJK KR'\n'U+7E41'='Noto Sans CJK KR'";
        let font = Config::parse(toml).unwrap().font;
        let found = rows(&mut Fonts::regional("en-US"), &font, "ABB\u{301}繁");
        let families: Vec<_> = found.iter().map(|r| r.families.join("+")).collect();
        let [own, mapped] = ["JetBrains Mono NL", "Noto Sans CJK KR"];
        assert_eq!(families, [own, mapped, mapped, ""]);
        assert!(found[3].missing);
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn the_answer_covers_exactly_what_the_terminal_draws() {
        let dir = tempfile::tempdir().unwrap();
        let text = "A｛e\u{301}é繁❤\u{fe0f}👩\u{200d}💻한";
        let script = format!("printf '%s' '{text}'; exec cat");
        let mut app = App::fixture(dir.path().join("config.toml"), &script);
        app.fonts = Fonts::regional("ja-JP");
        let (_, _, w, h) = app.margins();
        app.extent = PhysicalSize::new(w + 800, h + 24 * 22);
        app.pump_until(|a| {
            let grid = a.active().screen.term.grid();
            grid.display_iter().any(|cell| cell.c == '한')
        });
        let mut pixels = vec![0; (app.extent.width * app.extent.height * 4) as usize];
        app.paint(&mut pixels, false);
        for cell in text.graphemes(true).flat_map(cells_of) {
            // Drawing kept these very texts.
            app.fonts.mask(&cell);
        }
    }
}
