use super::Fonts;
use aconsole::config::Font;
use cosmic_text::{Attrs, Buffer, Family, FontSystem, Shaping, Weight, fontdb, ttf_parser};
use std::sync::Arc;
use unicode_properties::{UnicodeEmoji, emoji::EmojiStatus};
use unicode_script::{Script, UnicodeScript};
use unicode_segmentation::UnicodeSegmentation;

pub(crate) const DEFAULT_FAMILY: &str = "JetBrains Mono NL";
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

/// Whose shapes the characters shared by Chinese, Japanese, and Korean take.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Region {
    Taiwan,
    China,
    Japan,
    Korea,
}
impl Region {
    /// Read `font.cjk_locale` or a system locale such as `zh_Hant_HK.UTF-8@radical`.
    fn of(locale: &str) -> Option<Self> {
        let tag = locale.split(['.', '@']).next()?.to_ascii_lowercase();
        let has = |names: &[&str]| tag.split(['-', '_']).skip(1).any(|s| names.contains(&s));
        match tag.split(['-', '_']).next()? {
            "ja" => Some(Self::Japan),
            "ko" => Some(Self::Korea),
            // A stated script outranks the country it is used in.
            "zh" if has(&["hant"]) => Some(Self::Taiwan),
            "zh" if has(&["hans"]) => Some(Self::China),
            "zh" if has(&["tw", "hk", "mo"]) => Some(Self::Taiwan),
            "zh" if has(&["cn", "sg"]) => Some(Self::China),
            _ => None,
        }
    }
    fn families(self) -> [&'static str; 3] {
        match self {
            Self::Taiwan => ["Microsoft JhengHei", "Noto Sans CJK TC", "Noto Sans TC"],
            Self::China => ["Microsoft YaHei", "Noto Sans CJK SC", "Noto Sans SC"],
            Self::Japan => ["Yu Gothic", "Noto Sans CJK JP", "Noto Sans JP"],
            Self::Korea => ["Malgun Gothic", "Noto Sans CJK KR", "Noto Sans KR"],
        }
    }
    /// The region that draws `c`, where `shared` decides what several regions use.
    fn for_char(c: char, shared: Option<Self>) -> Option<Self> {
        match c.script() {
            Script::Bopomofo => Some(Self::Taiwan),
            Script::Hiragana | Script::Katakana => Some(Self::Japan),
            Script::Hangul => Some(Self::Korea),
            Script::Han => shared,
            _ => match c {
                // Sound marks and the length mark belong to no script of their own.
                '\u{3099}'..='\u{309c}'
                | '\u{30a0}'
                | '\u{30fb}'
                | '\u{30fc}'
                | '\u{ff70}'
                | '\u{ff9e}'
                | '\u{ff9f}' => Some(Self::Japan),
                '\u{3000}'..='\u{303f}' | '\u{ff01}'..='\u{ff60}' => shared,
                _ => None,
            },
        }
    }
}

// Advanced shaping can silently substitute a system font. Check coverage before
// shaping so that an explicit fallback gets a chance before that substitution.
/// The installed family `name`, if its face can draw the whole cluster.
fn named<'a>(
    fs: &mut FontSystem,
    name: &'a str,
    weight: Weight,
    cluster: impl IntoIterator<Item = char>,
) -> Option<Attrs<'a>> {
    let family = Family::Name(name);
    let id = fs.db().query(&fontdb::Query {
        families: &[family],
        weight,
        ..Default::default()
    })?;
    let face = fs.get_font(id)?;
    let mut chars = cluster.into_iter();
    if !chars.all(|c| face.rustybuzz().glyph_index(c).is_some()) {
        return None;
    }
    // Shaping skips faces that differ in any of these, such as a family that
    // is only condensed or italic.
    let info = fs.db().face(id)?;
    let attrs = Attrs::new().family(family).weight(info.weight);
    Some(attrs.stretch(info.stretch).style(info.style))
}

/// Joiners and variation selectors shape their neighbors. Fonts often lack a
/// glyph for them, and still draw the text correctly.
fn invisible(c: char) -> bool {
    matches!(c, '\u{200c}' | '\u{200d}' | '\u{fe00}'..='\u{fe0f}')
        // Tags spell the region of a flag.
        || matches!(c, '\u{e0020}'..='\u{e007f}' | '\u{e0100}'..='\u{e01ef}')
}

/// Whether the cluster asks to look like emoji, by default or through what follows
/// its first character. The text selector asks for the opposite.
fn emoji(cluster: &str) -> bool {
    let mut chars = cluster.chars();
    let Some(first) = chars.next().filter(|c| c.is_emoji_char()) else {
        return false;
    };
    match chars.next() {
        Some('\u{fe0e}') => false,
        // The emoji selector, a joiner, or a skin tone.
        Some('\u{fe0f}' | '\u{200d}' | '\u{1f3fb}'..='\u{1f3ff}') => true,
        _ => matches!(
            first.emoji_status(),
            EmojiStatus::EmojiPresentation
                | EmojiStatus::EmojiPresentationAndModifierBase
                | EmojiStatus::EmojiPresentationAndEmojiComponent
                | EmojiStatus::EmojiPresentationAndModifierAndEmojiComponent
        ),
    }
}

/// The font for one cluster. An explicit choice for its first character or for
/// emoji wins if that font has the rest of the cluster too.
fn attributes<'a>(fs: &mut FontSystem, font: &'a Font, cluster: &str, weight: Weight) -> Attrs<'a> {
    let mapped = (cluster.chars().next()).and_then(|c| font.codepoint_map.font(c));
    let emoji = (font.emoji_family.as_deref()).filter(|name| !name.trim().is_empty());
    mapped
        .into_iter()
        .chain(emoji.filter(|_| self::emoji(cluster)).map(str::trim))
        .find_map(|name| {
            let visible = cluster.chars().filter(|c| !invisible(*c));
            named(fs, name, weight, visible)
        })
        .unwrap_or_else(|| ordered(fs, font, cluster, weight))
}

/// The font for one cluster from the main font, the fallback list, and the region.
fn ordered<'a>(fs: &mut FontSystem, font: &'a Font, cluster: &str, weight: Weight) -> Attrs<'a> {
    let mono = Attrs::new().family(Family::Monospace).weight(weight);
    let primary = font
        .family
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    if primary.is_none() && cluster.is_ascii() {
        return mono;
    }
    let shared = Region::of(match font.cjk_locale.as_str() {
        "auto" => fs.locale(),
        choice => choice,
    });
    let first = cluster.chars().next();
    let region = first.and_then(|c| Region::for_char(c, shared));
    if primary.is_none() && region.is_none() && font.fallback.is_empty() {
        return mono;
    }
    // Some full-width punctuation in the embedded face has a one-cell advance.
    let names = primary
        .or(region.is_none().then_some(DEFAULT_FAMILY))
        .into_iter()
        .chain(font.fallback.iter().map(|s| s.trim()))
        .chain(
            region
                .into_iter()
                .flat_map(|r| -> [&'a str; 3] { r.families() }),
        );
    for name in names {
        if let Some(attrs) = named(fs, name, weight, cluster.chars()) {
            return attrs;
        }
    }
    mono
}

pub(super) fn shape(fs: &mut FontSystem, buffer: &mut Buffer, font: &Font, text: &str, bold: bool) {
    let weight = if bold { Weight::BOLD } else { Weight::NORMAL };
    // Terminal cells usually hold a single cluster. Mixed labels need spans
    // so a fallback for a Han character doesn't also replace adjacent Latin.
    let plain = text.is_ascii() && font.family.is_none() && !font.codepoint_map.has_ascii();
    if plain || text.graphemes(true).nth(1).is_none() {
        let attrs = attributes(fs, font, text, weight);
        buffer.set_text(fs, text, &attrs, Shaping::Advanced);
    } else {
        let spans: Vec<_> = text
            .graphemes(true)
            .map(|s| (s, attributes(fs, font, s, weight)))
            .collect();
        let default = Attrs::new().family(Family::Monospace).weight(weight);
        buffer.set_rich_text(fs, spans, &default, Shaping::Advanced, None);
    }
}

impl Fonts {
    /// Resolve the same regular ASCII face as shaping. Wide glyphs and bold
    /// variants share this grid, even when they come from another font. Fonts
    /// for single code points do not change it either.
    fn measure(&mut self, font: &Font, px: f32) -> Option<(f32, f32)> {
        let fs = self.system();
        let attrs = ordered(fs, font, "0", Weight::NORMAL);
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

    /// The embedded faces, plus stand-ins with the names of all regional faces.
    /// Two regions swap the regular and bold shapes, so their masks differ.
    #[cfg(test)]
    pub fn regional(locale: &str) -> Self {
        let mut db = embedded_fonts();
        let faces: Vec<_> = db.faces().cloned().collect();
        for (i, name) in ["TC", "SC", "JP", "KR"].iter().enumerate() {
            for (face, shape) in faces.iter().zip([i % 2, 1 - i % 2]) {
                let mut face = fontdb::FaceInfo {
                    source: faces[shape].source.clone(),
                    ..face.clone()
                };
                face.families[0].0 = format!("Noto Sans CJK {name}");
                db.push_face_info(face);
            }
        }
        db.set_monospace_family(DEFAULT_FAMILY);
        Self {
            system: Some(FontSystem::new_with_locale_and_db(locale.into(), db)),
            ..Default::default()
        }
    }

    /// The pixels last drawn for `text`.
    #[cfg(all(test, target_os = "linux"))]
    pub fn mask(&self, text: &str) -> &super::Mask {
        &self.cache[&(text.to_string(), false)]
    }

    #[cfg(all(test, target_os = "linux"))]
    pub fn drew(&self, text: &str) -> bool {
        self.cache.contains_key(&(text.to_string(), false))
    }

    /// The family of every glyph in one cell and whether it has the character,
    /// shaped exactly as for drawing.
    pub fn sources(&mut self, font: &Font, text: &str) -> Vec<(String, bool)> {
        let fs = self.system();
        let px = super::font_px(font, 1.);
        let mut buffer = Buffer::new(fs, cosmic_text::Metrics::new(px, px * 2.));
        shape(fs, &mut buffer, font, text, false);
        (buffer.layout_runs())
            .flat_map(|run| run.glyphs)
            .filter_map(|glyph| {
                let face = fs.db().face(glyph.font_id)?;
                Some((face.families.first()?.0.clone(), glyph.glyph_id != 0))
            })
            .collect()
    }

    /// The names of every installed family, in all languages the fonts state.
    pub fn families(&mut self) -> Vec<String> {
        family_names(self.system().db())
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

/// Sorted regardless of case, once per name however many weights a family has.
fn family_names(db: &fontdb::Database) -> Vec<String> {
    let mut names: Vec<_> = (db.faces())
        .flat_map(|face| &face.families)
        .map(|(name, _)| name.as_str())
        .filter(|name| !name.trim().is_empty())
        .collect();
    names.sort_unstable();
    names.dedup();
    names.sort_by_cached_key(|name| name.to_lowercase());
    names.into_iter().map(String::from).collect()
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
    let known = Region::Taiwan.families().into_iter().chain([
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

    const TRADITIONAL: &str = "Noto Sans CJK TC";

    fn check_default_faces(fs: &mut FontSystem) {
        let font = Config::safe().font;
        for (bold, bytes) in [(false, REGULAR), (true, BOLD)] {
            let mut buffer = Buffer::new(fs, Metrics::new(18., 24.));
            shape(fs, &mut buffer, &font, "W0=>", bold);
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
            shape(fs, &mut b, font, "W", false);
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

    /// The family and weight that draw each character of `text`.
    #[test]
    fn families_without_an_upright_normal_width_face_are_used() {
        let mut db = embedded_fonts();
        let mut face = db.faces().next().unwrap().clone();
        for (name, stretch, style) in [
            ("Narrow", fontdb::Stretch::Condensed, fontdb::Style::Normal),
            ("Slanted", fontdb::Stretch::Normal, fontdb::Style::Italic),
            ("Both", fontdb::Stretch::Expanded, fontdb::Style::Oblique),
        ] {
            face.families[0].0 = name.into();
            (face.stretch, face.style) = (stretch, style);
            db.push_face_info(face.clone());
        }
        let mut fs = font_system(db);
        for name in ["Narrow", "Slanted", "Both"] {
            let mut font = Config::safe().font;
            font.family = Some(name.into());
            for (text, bold) in [("A", false), ("é", true), ("A é", false)] {
                let found = faces(&mut fs, &font, text, bold);
                assert!(found.iter().all(|(n, _)| n == name), "{found:?}");
            }
        }
    }

    fn faces(fs: &mut FontSystem, font: &Font, text: &str, bold: bool) -> Vec<(String, Weight)> {
        let mut b = Buffer::new(fs, Metrics::new(18., 24.));
        shape(fs, &mut b, font, text, bold);
        let run = b.layout_runs().next().unwrap();
        run.glyphs
            .iter()
            .map(|g| {
                assert_ne!(g.glyph_id, 0, "{text}");
                let face = fs.db().face(g.font_id).unwrap();
                (face.families[0].0.clone(), face.weight)
            })
            .collect()
    }

    #[test]
    fn locales_name_a_region_in_every_common_spelling() {
        use Region::*;
        for (locale, expected) in [
            ("zh_TW.UTF-8", Some(Taiwan)),
            ("zh-Hant-HK", Some(Taiwan)),
            ("ZH-mo", Some(Taiwan)),
            ("zh_Hant_CN@radical", Some(Taiwan)),
            ("zh-Hans-TW", Some(China)),
            ("zh-CN", Some(China)),
            ("zh_SG.GB18030", Some(China)),
            ("ja-JP", Some(Japan)),
            ("ko_KR.eucKR", Some(Korea)),
            ("ko", Some(Korea)),
            ("en-US", None),
            ("en-TW", None),
            ("zh", None),
            ("C.UTF-8", None),
            ("", None),
        ] {
            assert_eq!(Region::of(locale), expected, "{locale}");
        }
        for choice in &aconsole::config::choices("font.cjk_locale")[1..] {
            assert!(Region::of(choice).is_some(), "{choice}");
        }
    }

    #[test]
    fn a_script_of_one_region_ignores_the_preference() {
        use Region::*;
        for shared in [None, Some(Taiwan), Some(Korea)] {
            for (text, expected) in [
                ("ㄅㆠ", Some(Taiwan)),
                ("あアーｱｰ゛・", Some(Japan)),
                ("한ㄱᄀ", Some(Korea)),
                ("繁骨国々，。「」　｛Ａ～", shared),
                ("Aé{-1€│😀", None),
            ] {
                for c in text.chars() {
                    assert_eq!(Region::for_char(c, shared), expected, "{c}");
                }
            }
        }
    }

    /// Settings with code point rules on top of `toml`.
    fn mapped(toml: &str, rules: &[(&str, &str)]) -> Font {
        let rules: String = (rules.iter())
            .map(|(range, font)| format!("'{range}'='{font}'\n"))
            .collect();
        let toml = format!("[font]\n{toml}\n[font.codepoint_map]\n{rules}");
        Config::parse(&toml).unwrap().font
    }

    #[test]
    fn code_point_rules_come_before_every_other_choice() {
        let [tc, jp] = ["Noto Sans CJK TC", "Noto Sans CJK JP"];
        let mut fonts = Fonts::regional("ja-JP");
        let mut names = |font: &Font, text: &str, bold| -> Vec<String> {
            let found = faces(fonts.system(), font, text, bold);
            found.into_iter().map(|(name, _)| name).collect()
        };
        for toml in [
            "",
            "fallback=['Noto Sans CJK KR']",
            "family='Noto Sans CJK KR'",
            "cjk_locale='zh-CN'",
        ] {
            let plain = mapped(toml, &[]);
            let rules = [("U+42", tc), ("U+FF5B-U+FF5C", tc), ("U+E9", "Missing")];
            let font = mapped(toml, &rules);
            for bold in [false, true] {
                // Plain English, a mixed label, and a font that is not installed.
                for text in ["ABC", "A｛B", "é", "B"] {
                    let mut wanted = names(&plain, text, bold);
                    for (name, c) in wanted.iter_mut().zip(text.chars()) {
                        if "B｛".contains(c) {
                            *name = tc.into();
                        }
                    }
                    assert_eq!(names(&font, text, bold), wanted, "{toml} {text}");
                }
            }
        }
        // The first code point decides for the whole cluster.
        let font = mapped("", &[("U+78", jp), ("U+301", tc)]);
        assert!(names(&font, "x\u{301}", false).iter().all(|n| n == jp));
        let font = mapped("", &[("U+301", tc)]);
        assert!((names(&font, "x\u{301}", false).iter()).all(|n| n == DEFAULT_FAMILY));
    }

    #[test]
    fn a_rule_without_the_glyph_leaves_the_normal_order() {
        let mut fonts = Fonts::regional("en-US");
        let text = ["繁", "A\u{489}", "❤\u{fe0f}"];
        for text in text {
            let plain = fonts.sources(&mapped("", &[]), text);
            let rules = [
                ("U+41", "Noto Sans CJK TC"),
                ("U+2000-U+D7FF", "Noto Sans CJK TC"),
            ];
            assert_eq!(fonts.sources(&mapped("", &rules), text), plain, "{text}");
        }
        // A selector without a glyph of its own does not make the font unfit.
        let font = mapped("", &[("U+2192", "Noto Sans CJK TC")]);
        for text in ["→", "→\u{fe0e}", "→\u{fe0f}", "→\u{200d}"] {
            let found = fonts.sources(&font, text);
            assert_eq!(found[0], ("Noto Sans CJK TC".into(), true), "{text:?}");
            assert!(found.iter().all(|(name, _)| name == "Noto Sans CJK TC"));
        }
    }

    #[test]
    fn emoji_are_told_from_text_by_property_and_sequence() {
        for cluster in [
            "😀",
            "⚡",
            "⚡\u{fe0f}",
            "❤\u{fe0f}",
            "©\u{fe0f}",
            "1\u{fe0f}\u{20e3}",
            "👍",
            "👍🏽",
            "☝🏽",
            "☝\u{fe0f}🏽",
            "👩\u{200d}💻",
            "❤\u{200d}🔥",
            "🇹🇼",
            "🏴\u{e0067}\u{e0062}\u{e007f}",
            // One cell of a longer sequence.
            "👩\u{200d}",
            "🏽",
            "🇹",
        ] {
            assert!(emoji(cluster), "{cluster:?}");
        }
        for cluster in [
            "",
            "A",
            "1",
            "1\u{20e3}",
            "©",
            "❤",
            "⚠",
            "☝",
            "❤\u{fe0e}",
            "⚡\u{fe0e}",
            "😀\u{fe0e}",
            "繁",
            "→\u{fe0f}",
            "क्\u{200d}",
            "\u{fe0f}",
            "\u{200d}",
        ] {
            assert!(!emoji(cluster), "{cluster:?}");
        }
    }

    #[test]
    fn the_emoji_font_draws_only_text_shown_as_emoji() {
        let [own, tc] = [DEFAULT_FAMILY, "Noto Sans CJK TC"];
        let mut fonts = Fonts::regional("en-US");
        let mut names = |font: &Font, text: &str| -> Vec<String> {
            let mut found: Vec<_> = (fonts.sources(font, text).into_iter())
                .map(|(name, _)| name)
                .collect();
            found.dedup();
            found
        };
        // The embedded face has these but no selectors or joiners.
        let shown = [
            ("⚡", tc),
            ("⚡\u{fe0f}", tc),
            ("⚡\u{200d}", tc),
            ("⚡\u{fe0e}", own),
            ("⚠", own),
            ("⚠\u{fe0f}", tc),
            ("⚠\u{fe0e}", own),
            ("©", own),
            ("©\u{fe0f}", tc),
            ("1\u{fe0f}", tc),
            ("1", own),
            ("A", own),
        ];
        let font = mapped("emoji_family=' Noto Sans CJK TC '", &[]);
        for (text, name) in shown {
            assert_eq!(names(&font, text), [name], "{text:?}");
        }
        assert_eq!(names(&font, "A⚡B⚠"), [own, tc, own]);
        // It comes before the main font and after a rule for the character.
        let kr = "Noto Sans CJK KR";
        let font = mapped(
            "emoji_family='Noto Sans CJK TC'\nfamily='Noto Sans CJK KR'",
            &[],
        );
        assert_eq!(names(&font, "⚡⚠"), [tc, kr]);
        let rule = [("U+26A1", kr)];
        let font = mapped("emoji_family='Noto Sans CJK TC'", &rule);
        assert_eq!(names(&font, "⚡"), [kr]);
        assert_eq!(names(&font, "⚠\u{fe0f}"), [tc]);
        // Without the font or the glyph, nothing changes.
        let plain = mapped("", &[]);
        for toml in ["emoji_family='Missing'", "emoji_family=' '"] {
            for (text, _) in shown {
                assert_eq!(names(&mapped(toml, &[]), text), names(&plain, text));
            }
        }
        let font = mapped("emoji_family='Noto Sans CJK TC'", &[]);
        for text in ["😀", "👩\u{200d}💻", "1\u{fe0f}\u{20e3}"] {
            assert_eq!(names(&font, text), names(&plain, text), "{text:?}");
        }
    }

    #[test]
    fn code_point_rules_keep_the_grid() {
        let mut fonts = Fonts::default();
        let plain = mapped("", &[]);
        let rules = [
            ("U+0-U+D7FF", "DejaVu Sans"),
            ("U+E000-U+10FFFF", "DejaVu Sans"),
        ];
        for dpi in [1., 1.5, 2.] {
            let wanted = fonts.metrics(&plain, dpi);
            assert_eq!(fonts.metrics(&mapped("", &rules), dpi), wanted);
        }
    }

    #[test]
    fn regional_faces_follow_the_setting_then_the_system_locale() {
        let [tc, sc, jp, kr] = ["TC", "SC", "JP", "KR"].map(|s| format!("Noto Sans CJK {s}"));
        let mut font = Config::safe().font;
        for (choice, system, expected) in [
            ("auto", "zh_TW.UTF-8", tc.as_str()),
            ("auto", "zh-Hant-HK", &tc),
            ("auto", "zh-CN", &sc),
            ("auto", "ja-JP", &jp),
            ("auto", "ko-KR", &kr),
            ("auto", "en-US", DEFAULT_FAMILY),
            ("auto", "", DEFAULT_FAMILY),
            ("zh-TW", "en-US", &tc),
            ("zh-CN", "zh-TW", &sc),
            ("ja-JP", "", &jp),
        ] {
            font.cjk_locale = choice.into();
            let mut fonts = Fonts::regional(system);
            for (bold, weight) in [(false, Weight::NORMAL), (true, Weight::BOLD)] {
                // The embedded face covers these, so the choice alone decides.
                let found = faces(fonts.system(), &font, "A｛é", bold);
                let latin = (DEFAULT_FAMILY.to_string(), weight);
                let wanted = [latin.clone(), (expected.to_string(), weight), latin];
                assert_eq!(found, wanted, "{choice} on {system}");
            }
        }
        // What the user names comes first, in the order given.
        font.cjk_locale = "zh-TW".into();
        let mut fonts = Fonts::regional("ja-JP");
        let mut one = |font: &Font| faces(fonts.system(), font, "｛", false).remove(0).0;
        font.fallback = vec!["Missing".into(), kr.clone(), sc.clone()];
        assert_eq!(one(&font), kr);
        font.fallback.swap(1, 2);
        assert_eq!(one(&font), sc);
        font.family = Some(jp.clone());
        assert_eq!(one(&font), jp);
        // Without a regional face, the embedded one still draws the character.
        font = Config::safe().font;
        font.cjk_locale = "zh-TW".into();
        let mut fs = font_system(embedded_fonts());
        assert_eq!(faces(&mut fs, &font, "｛", true)[0].0, DEFAULT_FAMILY);
    }

    #[test]
    #[cfg(target_os = "linux")]
    #[ignore = "requires fonts-noto-cjk, installed in the Debian desktop checks"]
    fn mixed_text_keeps_latin_and_uses_the_requested_cjk_faces() {
        let mut fonts = Fonts::default();
        let mut font = Config::safe().font;
        let fs = fonts.system();
        let noto = |s| format!("Noto Sans CJK {s}");
        let mut shapes = vec![];
        for (choice, name) in [
            ("zh-TW", "TC"),
            ("zh-CN", "SC"),
            ("ja-JP", "JP"),
            ("ko-KR", "KR"),
        ] {
            font.cjk_locale = choice.into();
            for bold in [false, true] {
                let names: Vec<_> = faces(fs, &font, "A繁骨国ㄅ，｛e\u{301}あ한", bold)
                    .into_iter()
                    .map(|(name, _)| name)
                    .collect();
                let (latin, shared) = (DEFAULT_FAMILY.to_string(), noto(name));
                let mut wanted = vec![shared; 10];
                wanted[0].clone_from(&latin);
                wanted[4] = noto("TC");
                wanted[7] = latin;
                wanted[8] = noto("JP");
                wanted[9] = noto("KR");
                assert_eq!(names, wanted);
            }
            let mut buffer = Buffer::new(fs, Metrics::new(18., 24.));
            shape(fs, &mut buffer, &font, "骨", false);
            shapes.push(buffer.layout_runs().next().unwrap().glyphs[0].glyph_id);
        }
        assert_ne!(
            shapes[0], shapes[1],
            "the regions draw this character differently"
        );
        font.fallback = vec![noto("JP"), noto("TC")];
        font.cjk_locale = "zh-TW".into();
        assert_eq!(faces(fs, &font, "繁", false)[0].0, noto("JP"));
        font.fallback.swap(0, 1);
        font.cjk_locale = "ja-JP".into();
        assert_eq!(faces(fs, &font, "繁", false)[0].0, noto("TC"));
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
        face.families[0].0 = TRADITIONAL.into();
        db.push_face_info(face);
        assert_eq!(name(&db, "Ag"), Some((TRADITIONAL.into(), Weight::NORMAL)));
        assert_eq!(name(&db, SAMPLE), None);
    }

    #[test]
    fn families_are_listed_once_with_their_translated_names() {
        let mut db = embedded_fonts();
        assert_eq!(family_names(&db), [DEFAULT_FAMILY]);
        let face = db.faces().next().unwrap().clone();
        let language = face.families[0].1;
        for names in [
            &["Zeta", "思源黑體"][..],
            &["alpha"],
            &["Beta", " "],
            &["ALPHA", "Beta"],
        ] {
            let mut face = face.clone();
            face.families = names.iter().map(|s| (s.to_string(), language)).collect();
            db.push_face_info(face);
        }
        let expected = ["ALPHA", "alpha", "Beta", DEFAULT_FAMILY, "Zeta", "思源黑體"];
        assert_eq!(family_names(&db), expected);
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
