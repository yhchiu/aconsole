use aconsole::config::{self, Font};
use cosmic_text::{Attrs, Buffer, Color, Family, FontSystem, Metrics, Shaping, SwashCache, Weight};
use std::collections::HashMap;
pub type Rgb = [u8; 3];

pub const FG: Rgb = [222, 230, 239];
pub const ACTIVE: Rgb = [47, 91, 133];
pub fn rgb(c: alacritty_terminal::vte::ansi::Color, p: &config::Colors) -> Rgb {
    use alacritty_terminal::vte::ansi::{Color::*, NamedColor::*};
    let n = match c {
        Spec(v) => return [v.r, v.g, v.b],
        Named(Background) => return p.background,
        Named(v) => v as usize,
        Indexed(v) => v as usize,
    };
    match n {
        0..16 => p.ansi[n],
        16..232 => {
            let x = n - 16;
            [x / 36, x / 6 % 6, x % 6].map(|a| [0, 95, 135, 175, 215, 255][a])
        }
        232..256 => [8 + (n as u8 - 232) * 10; 3],
        _ => p.foreground,
    }
}
pub fn metrics(f: &Font, dpi: f32) -> (u32, u32) {
    let px = (f.size * dpi * 4. / 3.).clamp(5., 160.);
    (
        (px * 0.61).ceil() as u32,
        (px * 1.25 * f.line_height).clamp(5., 400.).ceil() as u32,
    )
}
type Mask = Vec<(i32, i32, u8)>;
#[derive(Default)]
pub struct Fonts {
    system: Option<FontSystem>,
    cache: HashMap<(String, bool), Mask>,
    pub used: usize,
    pub high: usize,
    pub evictions: usize,
}
impl Fonts {
    pub fn clear(&mut self) {
        self.cache.clear();
        self.used = 0;
        self.evictions += 1
    }
}
pub struct Canvas<'a> {
    pub buf: &'a mut [u8],
    pub width: u32,
    pub height: u32,
    pub cw: u32,
    pub ch: u32,
    pub dpi: f32,
    pub fonts: &'a mut Fonts,
    pub font: &'a Font,
}
impl Canvas<'_> {
    pub fn rect(&mut self, x: u32, y: u32, w: u32, h: u32, c: Rgb) {
        let end = x.saturating_add(w).min(self.width);
        if x >= end {
            return;
        }
        for row in y..y.saturating_add(h).min(self.height) {
            let start = ((row * self.width + x) * 4) as usize;
            for p in self.buf[start..start + ((end - x) * 4) as usize].chunks_exact_mut(4) {
                p.copy_from_slice(&[c[0], c[1], c[2], 255])
            }
        }
    }
    pub fn text(&mut self, x: u32, y: u32, s: &str, c: Rgb) {
        self.run(x, y, s, c, false)
    }
    pub fn run(&mut self, x: u32, y: u32, s: &str, c: Rgb, bold: bool) {
        if s.is_empty() || s == " " || x >= self.width || y >= self.height {
            return;
        }
        let key = (s.chars().take(256).collect::<String>(), bold);
        if !self.fonts.cache.contains_key(&key) {
            let fs = self.fonts.system.get_or_insert_with(FontSystem::new);
            let size = (self.font.size * self.dpi * 4. / 3.).clamp(5., 160.);
            let mut b = Buffer::new(fs, Metrics::new(size, self.ch as f32));
            b.set_size(fs, Some(self.width as f32), Some(self.ch as f32));
            let attrs = Attrs::new().weight(if bold { Weight::BOLD } else { Weight::NORMAL });
            for name in self
                .font
                .family
                .iter()
                .map(|s| Family::Name(s))
                .chain([Family::Monospace])
                .chain(self.font.fallback.iter().map(|s| Family::Name(s)))
            {
                b.set_text(fs, &key.0, &attrs.clone().family(name), Shaping::Advanced);
                if b.layout_runs()
                    .all(|r| r.glyphs.iter().all(|g| g.glyph_id != 0))
                {
                    break;
                }
            }
            let mut dots = vec![];
            b.draw(
                fs,
                &mut SwashCache::new(),
                Color::rgb(255, 255, 255),
                |x, y, _, _, v| dots.push((x, y, v.a())),
            );
            let bytes = dots.capacity() * size_of::<(i32, i32, u8)>() + key.0.capacity() + 96;
            if self.fonts.used + bytes > 64 << 20 || self.fonts.cache.len() >= 8192 {
                self.fonts.clear()
            }
            self.fonts.used += bytes;
            self.fonts.high = self.fonts.high.max(self.fonts.used);
            self.fonts.cache.insert(key.clone(), dots);
        }
        for &(dx, dy, a) in &self.fonts.cache[&key] {
            let (xx, yy) = (x.wrapping_add_signed(dx), y.wrapping_add_signed(dy));
            if xx >= self.width || yy >= self.height {
                continue;
            }
            let i = ((yy * self.width + xx) * 4) as usize;
            for (p, v) in self.buf[i..i + 3].iter_mut().zip(c) {
                *p = ((v as u16 * a as u16 + *p as u16 * (255 - a as u16)) / 255) as u8
            }
        }
    }
}
#[test]
fn scale() {
    let f = aconsole::config::Config::safe().font;
    assert!(metrics(&f, 2.).0 > metrics(&f, 1.).0);
}
#[test]
fn truecolor() {
    use alacritty_terminal::vte::ansi::{Color, Rgb};
    let mut p = aconsole::config::Config::safe().colors;
    p.ansi[1] = [8, 7, 6];
    assert_eq!(rgb(Color::Indexed(1), &p), [8, 7, 6]);
    assert_eq!(rgb(Color::Spec(Rgb { r: 1, g: 2, b: 3 }), &p), [1, 2, 3]);
}

impl Fonts {
    pub fn settings_font(&mut self) -> Option<egui::FontData> {
        let db = self.system.get_or_insert_with(FontSystem::new).db();
        for family in [
            "Microsoft JhengHei",
            "Noto Sans CJK TC",
            "Noto Sans TC",
            "Noto Sans CJK SC",
            "Microsoft YaHei",
        ] {
            if let Some(id) = db.query(&cosmic_text::fontdb::Query {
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
