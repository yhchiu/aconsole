use super::Fonts;
use aconsole::{config::Font, lang::Lang};
use cosmic_text::{Attrs, Buffer, Family, FontSystem, Shaping, Weight, fontdb};
use std::sync::Arc;
use unicode_script::{Script, UnicodeScript};
use unicode_segmentation::UnicodeSegmentation;

pub(crate) const DEFAULT_FAMILY: &str = "JetBrains Mono NL";
const TRADITIONAL: [&str; 3] = ["Microsoft JhengHei", "Noto Sans CJK TC", "Noto Sans TC"];
static REGULAR: &[u8] = include_bytes!("../../assets/jetbrains-mono/JetBrainsMonoNL-Regular.ttf");
static BOLD: &[u8] = include_bytes!("../../assets/jetbrains-mono/JetBrainsMonoNL-Bold.ttf");

fn embedded_fonts() -> fontdb::Database {
    let mut db = fontdb::Database::new();
    for bytes in [REGULAR, BOLD] {
        db.load_font_source(fontdb::Source::Binary(Arc::new(bytes)));
    }
    db
}

fn font_system(mut db: fontdb::Database) -> FontSystem {
    // Fontconfig can set its own generic families while loading system fonts.
    db.set_monospace_family(DEFAULT_FAMILY);
    let locale = sys_locale::get_locale().unwrap_or_else(|| "en-US".into());
    FontSystem::new_with_locale_and_db(locale, db)
}

fn traditional_char(c: char) -> bool {
    matches!(c.script(), Script::Han | Script::Bopomofo)
        || matches!(c, '\u{3000}'..='\u{303f}' | '\u{ff01}'..='\u{ff60}')
}

// Advanced shaping can silently substitute a system font. Check coverage before
// shaping so that an explicit fallback gets a chance before that substitution.
fn attributes<'a>(
    fs: &mut FontSystem,
    font: &'a Font,
    lang: Lang,
    cluster: &str,
    weight: Weight,
) -> Attrs<'a> {
    let mono = Attrs::new().family(Family::Monospace).weight(weight);
    let primary = font
        .family
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let prefer_tc = lang.0 && cluster.starts_with(traditional_char);
    if primary.is_none() && !prefer_tc && (font.fallback.is_empty() || cluster.is_ascii()) {
        return mono;
    }
    // Some full-width punctuation in the embedded face has a one-cell advance.
    let preferred = if prefer_tc { &TRADITIONAL[..] } else { &[] };
    let names = primary
        .or((!prefer_tc).then_some(DEFAULT_FAMILY))
        .into_iter()
        .chain(font.fallback.iter().map(|s| s.trim()))
        .chain(preferred.iter().copied());
    for name in names {
        let family = Family::Name(name);
        let Some(id) = fs.db().query(&fontdb::Query {
            families: &[family],
            weight,
            ..Default::default()
        }) else {
            continue;
        };
        if let Some(face) = fs.get_font(id)
            && cluster
                .chars()
                .all(|c| face.rustybuzz().glyph_index(c).is_some())
            && let Some(info) = fs.db().face(id)
        {
            return Attrs::new().family(family).weight(info.weight);
        }
    }
    mono
}

pub(super) fn shape(
    fs: &mut FontSystem,
    buffer: &mut Buffer,
    font: &Font,
    lang: Lang,
    text: &str,
    bold: bool,
) {
    let weight = if bold { Weight::BOLD } else { Weight::NORMAL };
    // Terminal cells usually hold a single cluster. Mixed labels need spans
    // so a fallback for a Han character doesn't also replace adjacent Latin.
    if (text.is_ascii() && font.family.is_none()) || text.graphemes(true).nth(1).is_none() {
        let attrs = attributes(fs, font, lang, text, weight);
        buffer.set_text(fs, text, &attrs, Shaping::Advanced);
    } else {
        let spans: Vec<_> = text
            .graphemes(true)
            .map(|s| (s, attributes(fs, font, lang, s, weight)))
            .collect();
        let default = Attrs::new().family(Family::Monospace).weight(weight);
        buffer.set_rich_text(fs, spans, &default, Shaping::Advanced, None);
    }
}

impl Fonts {
    pub(super) fn system(&mut self) -> &mut FontSystem {
        self.system.get_or_insert_with(|| {
            // Insert the embedded faces first so they win ties with installed copies.
            let mut db = embedded_fonts();
            db.load_system_fonts();
            font_system(db)
        })
    }

    pub fn settings_font(&mut self) -> Option<egui::FontData> {
        let db = self.system().db();
        for family in TRADITIONAL
            .into_iter()
            .chain(["Noto Sans CJK SC", "Microsoft YaHei"])
        {
            if let Some(id) = db.query(&fontdb::Query {
                families: &[Family::Name(family)],
                ..Default::default()
            }) {
                return db.with_face_data(id, |bytes, index| {
                    let mut data = egui::FontData::from_owned(bytes.to_vec());
                    data.index = index;
                    data
                });
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::draw::{Canvas, metrics};
    use aconsole::config::Config;
    use cosmic_text::Metrics;

    fn check_default_faces(fs: &mut FontSystem) {
        let font = Config::safe().font;
        for (bold, bytes) in [(false, REGULAR), (true, BOLD)] {
            let mut buffer = Buffer::new(fs, Metrics::new(18., 24.));
            shape(fs, &mut buffer, &font, Lang(true), "W0=>", bold);
            let run = buffer.layout_runs().next().unwrap();
            assert_eq!(run.glyphs.len(), 4);
            for g in run.glyphs {
                assert_ne!(g.glyph_id, 0);
                assert!(std::ptr::eq(fs.get_font(g.font_id).unwrap().data(), bytes));
            }
        }
    }

    #[test]
    fn configured_faces_precede_automatic_substitution() {
        let mut db = embedded_fonts();
        // Two independent names with known coverage, even on a headless host.
        let mut face = db.faces().next().unwrap().clone();
        for name in ["First", "Second"] {
            face.families[0].0 = name.into();
            db.push_face_info(face.clone());
        }
        let mut fs = font_system(db);
        let mut font = Config::safe().font;
        font.fallback = vec!["Unavailable".into(), "First".into(), "Second".into()];
        let select = |fs: &mut FontSystem, font: &Font| {
            let mut b = Buffer::new(fs, Metrics::new(18., 24.));
            shape(fs, &mut b, font, Lang(false), "W", false);
            let id = b.layout_runs().next().unwrap().glyphs[0].font_id;
            fs.db().face(id).unwrap().families[0].0.clone()
        };
        assert_eq!(select(&mut fs, &font), DEFAULT_FAMILY);
        font.family = Some("Second".into());
        assert_eq!(select(&mut fs, &font), "Second");
        font.family = Some("Missing".into());
        assert_eq!(select(&mut fs, &font), "First");
        font.fallback.clear();
        assert_eq!(select(&mut fs, &font), DEFAULT_FAMILY);
    }

    #[test]
    #[cfg(target_os = "linux")]
    #[ignore = "requires fonts-noto-cjk, installed in the Debian desktop checks"]
    fn mixed_text_keeps_latin_and_uses_the_requested_cjk_faces() {
        let mut fonts = Fonts::default();
        let mut font = Config::safe().font;
        let fs = fonts.system();
        let mut buffer = Buffer::new(fs, Metrics::new(18., 24.));
        for bold in [false, true] {
            shape(
                fs,
                &mut buffer,
                &font,
                Lang(true),
                "A繁ㄅ｛，e\u{301}あ한",
                bold,
            );
            let run = buffer.layout_runs().next().unwrap();
            assert_eq!(run.glyphs.len(), 8);
            for (i, g) in run.glyphs.iter().enumerate() {
                assert_ne!(g.glyph_id, 0, "{i}");
                let face = fs.db().face(g.font_id).unwrap();
                let name = face.families[0].0.as_str();
                match i {
                    0 | 5 => assert_eq!(name, DEFAULT_FAMILY),
                    1..=4 => assert!(TRADITIONAL.contains(&name), "{name}"),
                    _ => assert_ne!(name, DEFAULT_FAMILY),
                }
            }
        }
        font.fallback = vec!["Noto Sans CJK JP".into(), "Noto Sans CJK TC".into()];
        shape(fs, &mut buffer, &font, Lang(true), "繁", false);
        let id = buffer.layout_runs().next().unwrap().glyphs[0].font_id;
        assert_eq!(fs.db().face(id).unwrap().families[0].0, "Noto Sans CJK JP");
        assert!(fonts.settings_font().is_some());
    }

    #[test]
    fn embedded_faces_work_without_installed_fonts() {
        let mut fs = font_system(embedded_fonts());
        assert_eq!(fs.db().len(), 2);
        check_default_faces(&mut fs);
    }

    #[test]
    fn settings_first_and_cache_clear_keep_the_embedded_defaults() {
        let mut fonts = Fonts::default();
        assert!(fonts.system.is_none());
        let _ = fonts.settings_font();
        check_default_faces(fonts.system());
        fonts.clear();
        assert!(fonts.system.is_some());
        check_default_faces(fonts.system());
    }

    #[test]
    fn regular_and_bold_ascii_stay_in_their_columns() {
        let font = Config::safe().font;
        let mut fonts = Fonts {
            system: Some(font_system(embedded_fonts())),
            ..Default::default()
        };
        for dpi in [1., 1.25, 1.5, 2.] {
            let (cw, ch) = metrics(&font, dpi);
            fonts.clear();
            let mut pixels = vec![0; (cw * 3 * ch * 4) as usize];
            let mut canvas = Canvas {
                buf: &mut pixels,
                bgra: false,
                width: cw * 3,
                height: ch,
                cw,
                ch,
                dpi,
                fonts: &mut fonts,
                font: &font,
                lang: Lang(false),
            };
            for bold in [false, true] {
                for byte in b'!'..=b'~' {
                    let s = char::from(byte).to_string();
                    canvas.run(cw, 0, &s, [255; 3], bold);
                    let dots = &canvas.fonts.cache[&(s, bold)];
                    assert!(dots.iter().any(|&(_, _, a)| a > 0));
                    assert!(dots.iter().all(|&(x, _, _)| (0..cw as i32).contains(&x)));
                }
            }
            assert_ne!(
                fonts.cache[&("W".into(), false)],
                fonts.cache[&("W".into(), true)]
            );
        }
    }
}
