use super::Fonts;
use aconsole::{config::Font, lang::Lang};
use cosmic_text::{Attrs, Buffer, Family, FontSystem, Shaping, Weight, fontdb, ttf_parser};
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
    /// Resolve the same regular ASCII face as shaping. Wide glyphs and bold
    /// variants share this grid, even when they come from another font.
    fn measure(&mut self, font: &Font, px: f32) -> Option<(f32, f32)> {
        let fs = self.system();
        let attrs = attributes(fs, font, Lang(false), "0", Weight::NORMAL);
        let id = fs.db().query(&fontdb::Query {
            families: &[attrs.family],
            ..Default::default()
        })?;
        let face = fs.get_font(id)?;
        let face = face.rustybuzz();
        let em = face.units_per_em() as f32;
        let advance = face.glyph_hor_advance(face.glyph_index('0')?)?;
        let width = (f32::from(advance) * px / em).round();
        // Reserve whole pixels on each side of the baseline independently.
        let ascent = (f32::from(face.ascender()) * px / em).ceil();
        let descent = (-f32::from(face.descender()) * px / em).ceil();
        let gap = (f32::from(face.line_gap()) * px / em).round();
        let height = ascent + descent + gap;
        (width > 0. && height > 0.).then_some((width, height))
    }

    pub fn metrics(&mut self, font: &Font, dpi: f32) -> (u32, u32) {
        let px = super::font_px(font, dpi);
        let (width, height) = self.measure(font, px).unwrap_or_else(|| {
            // Keep the original sizing rule for faces without usable metrics.
            ((px * 0.61).ceil(), px * 1.25)
        });
        let extra = (font.letter_spacing as f32 * dpi).round();
        (
            (width + extra).clamp(2., 400.) as u32,
            (height * font.line_height).clamp(5., 400.).ceil() as u32,
        )
    }

    pub(super) fn system(&mut self) -> &mut FontSystem {
        self.system.get_or_insert_with(|| {
            // Insert the embedded faces first so they win ties with installed copies.
            let mut db = embedded_fonts();
            db.load_system_fonts();
            font_system(db)
        })
    }

    /// A font for the Chinese text in the settings window, which egui cannot find itself.
    pub fn settings_font(&mut self) -> Option<egui::FontData> {
        let db = self.system().db();
        db.with_face_data(settings_face(db, SAMPLE)?, |bytes, index| {
            let mut data = egui::FontData::from_owned(bytes.to_vec());
            data.index = index;
            data
        })
    }
}

/// Characters from the Traditional Chinese interface. A font without them would
/// leave boxes in the settings window.
const SAMPLE: &str = "繁體中文設定儲存關閉鍵盤啟動遞補";

/// Prefer families known to read well, then take any installed font with these characters.
fn settings_face(db: &fontdb::Database, sample: &str) -> Option<fontdb::ID> {
    let covers = |&id: &fontdb::ID| {
        let check = |bytes: &[u8], index| {
            // Bitmap fonts map characters too, but egui draws only outlines.
            ttf_parser::Face::parse(bytes, index).is_ok_and(|face| {
                sample.chars().all(|c| {
                    face.glyph_index(c)
                        .is_some_and(|glyph| face.glyph_bounding_box(glyph).is_some())
                })
            })
        };
        db.with_face_data(id, check).unwrap_or(false)
    };
    let known = TRADITIONAL.into_iter().chain([
        "Noto Sans CJK SC",
        "Microsoft YaHei",
        "Source Han Sans TC",
        "WenQuanYi Micro Hei",
        "WenQuanYi Zen Hei",
        "Droid Sans Fallback",
    ]);
    known
        .filter_map(|family| {
            db.query(&fontdb::Query {
                families: &[Family::Name(family)],
                ..Default::default()
            })
        })
        .find(covers)
        .or_else(|| {
            let mut faces: Vec<_> = db.faces().collect();
            faces.sort_by_key(|f| {
                let weight = f.weight.0.abs_diff(Weight::NORMAL.0);
                (f.style != fontdb::Style::Normal, weight)
            });
            faces.into_iter().map(|f| f.id).find(covers)
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::draw::Canvas;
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
    fn embedded_grid_matches_measured_advances_and_baselines() {
        let mut fonts = Fonts {
            system: Some(font_system(embedded_fonts())),
            ..Default::default()
        };
        let mut font = Config::safe().font;
        for (size, expected) in [
            (10., (8, 18)),
            (11., (9, 20)),
            (12., (10, 22)),
            (13., (10, 24)),
            (14., (11, 26)),
            (15., (12, 27)),
            (16., (13, 29)),
        ] {
            font.size = size;
            assert_eq!(fonts.metrics(&font, 1.), expected, "{size}pt");
        }
        font.family = Some("Missing".into());
        font.fallback = vec![DEFAULT_FAMILY.into()];
        font.size = 12.;
        font.letter_spacing = -1;
        assert_eq!(fonts.metrics(&font, 1.), (9, 22));
        assert_eq!(fonts.metrics(&font, 2.), (17, 43));
        font.letter_spacing = 2;
        font.line_height = 1.5;
        assert_eq!(fonts.metrics(&font, 1.25), (15, 41));
        font.size = 1.;
        font.letter_spacing = -4;
        assert_eq!(fonts.metrics(&font, 1.).0, 2);
    }

    #[test]
    fn unusable_face_keeps_legacy_dimensions_and_spacing_controls() {
        let mut fonts = Fonts {
            system: Some(font_system(fontdb::Database::new())),
            ..Default::default()
        };
        let mut font = Config::safe().font;
        font.size = 14.;
        assert_eq!(fonts.metrics(&font, 1.), (12, 24));
        font.letter_spacing = 1;
        font.line_height = 1.5;
        assert_eq!(fonts.metrics(&font, 1.), (13, 35));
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
    fn settings_use_any_installed_font_that_has_the_characters() {
        let name = |db: &fontdb::Database, sample| {
            let face = db.face(settings_face(db, sample)?)?;
            Some((face.families[0].0.clone(), face.weight))
        };
        // The embedded font stands in for a font of an unlisted family.
        let mut db = embedded_fonts();
        let regular = Some((DEFAULT_FAMILY.into(), Weight::NORMAL));
        assert_eq!(name(&db, "Ag"), regular);
        assert_eq!(name(&db, SAMPLE), None);
        // A listed family comes first, but only with the characters it needs.
        let mut face = db.faces().next().unwrap().clone();
        face.families[0].0 = TRADITIONAL[1].into();
        db.push_face_info(face);
        assert_eq!(
            name(&db, "Ag"),
            Some((TRADITIONAL[1].into(), Weight::NORMAL))
        );
        assert_eq!(name(&db, SAMPLE), None);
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
    #[cfg(target_os = "linux")]
    #[ignore = "requires fonts-noto-cjk, installed in the Debian desktop checks"]
    fn a_narrower_latin_face_controls_the_grid_only_when_selected() {
        let mut fonts = Fonts::default();
        let mut font = Config::safe().font;
        font.fallback = vec!["Noto Sans Mono CJK TC".into()];
        assert_eq!(fonts.metrics(&font, 1.), (10, 22));
        font.family = Some("Missing".into());
        let narrow = fonts.metrics(&font, 1.);
        assert_eq!(narrow.0, 8);
        font.family = font.fallback.pop();
        assert_eq!(fonts.metrics(&font, 1.), narrow);
    }

    #[test]
    fn tight_spacing_contains_marks_and_pairs_within_their_columns() {
        let mut fonts = Fonts {
            system: Some(font_system(embedded_fonts())),
            ..Default::default()
        };
        let mut font = Config::safe().font;
        font.letter_spacing = -4;
        let (cw, ch) = fonts.metrics(&font, 1.);
        for (s, cols) in [("W", 1), ("e\u{301}", 1), ("=>", 2), ("中", 2)] {
            let mut pixels = vec![0; (cw * 4 * ch * 4) as usize];
            let mut canvas = Canvas {
                buf: &mut pixels,
                bgra: false,
                width: cw * 4,
                height: ch,
                cw,
                ch,
                dpi: 1.,
                fonts: &mut fonts,
                font: &font,
                lang: Lang(false),
            };
            canvas.run(cw, 0, s, [255; 3], true);
            let dots = &canvas.fonts.cache[&(s.into(), true)];
            assert!(!dots.is_empty());
            assert!(
                dots.iter()
                    .all(|&(x, _, _)| (0..(cols * cw) as i32).contains(&x))
            );
        }
    }

    #[test]
    fn regular_and_bold_ascii_stay_in_their_columns() {
        let font = Config::safe().font;
        let mut fonts = Fonts {
            system: Some(font_system(embedded_fonts())),
            ..Default::default()
        };
        for dpi in [1., 1.25, 1.5, 2.] {
            let (cw, ch) = fonts.metrics(&font, dpi);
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
