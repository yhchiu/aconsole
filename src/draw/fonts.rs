use super::Fonts;
use cosmic_text::{Family, FontSystem, fontdb};
use std::sync::Arc;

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
        for family in [
            "Microsoft JhengHei",
            "Noto Sans CJK TC",
            "Noto Sans TC",
            "Noto Sans CJK SC",
            "Microsoft YaHei",
        ] {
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
    use cosmic_text::{Attrs, Buffer, Metrics, Shaping, Weight};

    fn check_default_faces(fs: &mut FontSystem) {
        for (weight, bytes) in [(Weight::NORMAL, REGULAR), (Weight::BOLD, BOLD)] {
            let attrs = Attrs::new().family(Family::Monospace).weight(weight);
            let mut buffer = Buffer::new(fs, Metrics::new(18., 24.));
            buffer.set_text(fs, "W0=>", &attrs, Shaping::Advanced);
            let run = buffer.layout_runs().next().unwrap();
            assert_eq!(run.glyphs.len(), 4);
            for g in run.glyphs {
                assert_ne!(g.glyph_id, 0);
                assert!(std::ptr::eq(fs.get_font(g.font_id).unwrap().data(), bytes));
            }
        }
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
