use aconsole::config::{self, Font};
use aconsole::lang::Lang;
use cosmic_text::{Buffer, Color, FontSystem, Metrics, SwashCache};
use std::collections::HashMap;
use unicode_segmentation::UnicodeSegmentation;

mod fonts;
pub(crate) use fonts::DEFAULT_FAMILY;
pub type Rgb = [u8; 3];

/// Interface colors derived from the selected scheme and interface overrides.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Theme {
    pub bg: Rgb,
    pub fg: Rgb,
    pub bar: Rgb,
    pub raised: Rgb,
    pub border: Rgb,
    pub hover: Rgb,
    pub muted: Rgb,
    pub faint: Rgb,
    pub accent: Rgb,
    pub selection: Rgb,
    pub mark: Rgb,
    pub ok: Rgb,
    pub warn: Rgb,
    pub danger: Rgb,
    pub dark: bool,
}
pub fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    [0, 1, 2].map(|i| (a[i] as f32 + (b[i] as f32 - a[i] as f32) * t).round() as u8)
}
pub fn luma(c: Rgb) -> f32 {
    (0.2126 * c[0] as f32 + 0.7152 * c[1] as f32 + 0.0722 * c[2] as f32) / 255.
}
/// The WCAG 2 contrast ratio, from 1 to 21.
pub fn contrast(a: Rgb, b: Rgb) -> f32 {
    let light = |c: Rgb| {
        let [r, g, b] = c.map(|v| {
            let v = v as f32 / 255.;
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        });
        0.2126 * r + 0.7152 * g + 0.0722 * b + 0.05
    };
    let (a, b) = (light(a), light(b));
    a.max(b) / a.min(b)
}
/// The least contrast that keeps normal-sized text readable (WCAG 2 level AA).
pub const READABLE: f32 = 4.5;
/// `text` if it is readable on `bg`, otherwise the first alternative that is.
/// Either black or white always qualifies.
pub fn readable_on(bg: Rgb, text: Rgb, alternatives: [Rgb; 2]) -> Rgb {
    let [first, second] = alternatives;
    [text, first, second, [0; 3], [255; 3]]
        .into_iter()
        .find(|&c| contrast(c, bg) >= READABLE)
        .unwrap_or(text)
}
/// The terminal and interface may have opposite light/dark schemes.
pub fn automatic_window_border(background: Rgb, focused: bool) -> Rgb {
    let contrast = if luma(background) < 0.5 {
        [255; 3]
    } else {
        [0; 3]
    };
    mix(background, contrast, if focused { 0.375 } else { 0.22 })
}
impl Theme {
    pub fn active_tab_fill(&self) -> Rgb {
        mix(self.bar, self.accent, 0.3)
    }

    pub fn automatic(scheme: &str, foreground: Option<Rgb>, background: Option<Rgb>) -> Self {
        let c = &aconsole::scheme::interface(scheme).colors;
        let bg = background.unwrap_or(c.background);
        let fg = foreground.unwrap_or(c.foreground);
        let dark = luma(bg) < 0.5;
        let warn = c.ansi[3];
        // Of the surfaces that carry secondary text, `nearest` is closest to it.
        let (bar, raised, nearest) = if dark {
            let raised = mix(bg, fg, 0.09);
            (mix(bg, [0; 3], 0.28), raised, raised)
        } else {
            let bar = mix(bg, fg, 0.07);
            (bar, mix(bg, [255; 3], 0.75), bar)
        };
        // Soften secondary text only as far as it stays readable there.
        let muted = (62..100)
            .map(|t| mix(bg, fg, t as f32 / 100.))
            .find(|&c| contrast(c, nearest) >= READABLE)
            .unwrap_or(fg);
        Self {
            bg,
            fg,
            bar,
            raised,
            border: mix(bg, fg, 0.2),
            hover: mix(bg, fg, 0.12),
            muted,
            faint: mix(bg, fg, 0.38),
            accent: c.ansi[4],
            selection: c.selection,
            mark: mix(bg, warn, 0.4),
            ok: c.ansi[2],
            warn,
            danger: c.ansi[1],
            dark,
        }
    }
    pub fn new(ui: &config::Ui) -> Self {
        let o = &ui.colors;
        let t = Self::automatic(&ui.theme, o.foreground, o.background);
        Self {
            bar: o.bar.unwrap_or(t.bar),
            raised: o.raised.unwrap_or(t.raised),
            border: o.border.unwrap_or(t.border),
            hover: o.hover.unwrap_or(t.hover),
            muted: o.muted.unwrap_or(t.muted),
            faint: o.faint.unwrap_or(t.faint),
            accent: o.accent.unwrap_or(t.accent),
            selection: o.selection.unwrap_or(t.selection),
            mark: o.mark.unwrap_or(t.mark),
            ok: o.ok.unwrap_or(t.ok),
            warn: o.warn.unwrap_or(t.warn),
            danger: o.danger.unwrap_or(t.danger),
            ..t
        }
    }
}
/// Display width of a string in terminal cells.
pub fn cells(s: &str) -> u32 {
    unicode_width::UnicodeWidthStr::width(s) as u32
}
/// The longest end of `s` that fits in `max` cells, to keep a caret in view.
pub fn tail(s: &str, max: u32) -> &str {
    let mut start = 0;
    while cells(&s[start..]) > max {
        start += s[start..].chars().next().map_or(1, char::len_utf8);
    }
    &s[start..]
}
/// Shorten `s` to at most `max` cells, ending with an ellipsis when cut.
pub fn ellipsize(s: &str, max: u32) -> String {
    if cells(s) <= max {
        return s.into();
    }
    if max == 0 {
        return String::new();
    }
    let mut n = 0;
    let mut out: String = s
        .chars()
        .take_while(|&ch| {
            n += unicode_width::UnicodeWidthChar::width(ch).unwrap_or(0) as u32;
            n < max
        })
        .collect();
    out.push('…');
    out
}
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
fn font_px(f: &Font, dpi: f32) -> f32 {
    (f.size * dpi * 4. / 3.).clamp(5., 160.)
}
type Mask = Vec<(i32, i32, u8)>;
#[derive(Default)]
pub struct Fonts {
    system: Option<FontSystem>,
    pub rows: Option<Rows>,
    #[cfg(test)]
    pub reused: usize,
    cache: HashMap<(String, bool), Mask>,
    pub used: usize,
    pub high: usize,
    pub high_entries: usize,
    pub evictions: usize,
}
impl Fonts {
    pub fn clear(&mut self) {
        self.rows = None;
        self.cache.clear();
        self.used = 0;
        self.evictions += 1
    }
}
pub struct Canvas<'a> {
    pub buf: &'a mut [u8],
    pub bgra: bool,
    pub width: u32,
    pub height: u32,
    pub cw: u32,
    pub ch: u32,
    pub dpi: f32,
    pub fonts: &'a mut Fonts,
    pub font: &'a Font,
    pub lang: Lang,
}
impl Canvas<'_> {
    fn channels(&self, [r, g, b]: Rgb) -> Rgb {
        if self.bgra { [b, g, r] } else { [r, g, b] }
    }

    fn invalidate_rows(&mut self, x: u32, y: u32, w: u32, h: u32) {
        if let Some(rows) = &self.fonts.rows
            && x < rows.right
            && x.saturating_add(w) > rows.border
            && y < rows.bottom
            && y.saturating_add(h) > rows.top
        {
            self.fonts.rows = None;
        }
    }

    pub fn rect(&mut self, x: u32, y: u32, w: u32, h: u32, c: Rgb) {
        self.invalidate_rows(x, y, w, h);
        let end = x.saturating_add(w).min(self.width);
        if x >= end {
            return;
        }
        let [r, g, b] = self.channels(c);
        // Keep the store a whole pixel even when invalidating retained rows.
        let (pixels, _) = self.buf.as_chunks_mut::<4>();
        for row in y..y.saturating_add(h).min(self.height) {
            let start = row as usize * self.width as usize;
            pixels[start + x as usize..start + end as usize].fill([r, g, b, 255]);
        }
    }
    /// Blend `c` over the frame with opacity `a` (0 to 255).
    pub fn blend(&mut self, x: u32, y: u32, w: u32, h: u32, c: Rgb, a: u8) {
        self.invalidate_rows(x, y, w, h);
        let end = x.saturating_add(w).min(self.width);
        if x >= end || a == 0 {
            return;
        }
        let a = a as u16;
        let c = self.channels(c);
        for row in y..y.saturating_add(h).min(self.height) {
            let start = ((row * self.width + x) * 4) as usize;
            for p in self.buf[start..start + ((end - x) * 4) as usize].chunks_exact_mut(4) {
                for (p, v) in p.iter_mut().zip(c) {
                    *p = ((v as u16 * a + *p as u16 * (255 - a)) / 255) as u8
                }
            }
        }
    }
    /// Filled rectangle with corners cut to an approximate radius `r`.
    pub fn round(&mut self, x: u32, y: u32, w: u32, h: u32, r: u32, c: Rgb) {
        let r = r.min(w / 2).min(h / 2);
        for i in 0..h {
            let d = if i < r {
                r - i
            } else if i + r >= h {
                i + r + 1 - h
            } else {
                0
            };
            let inset = if d == 0 {
                0
            } else {
                let (rf, df) = (r as f32, d as f32 - 0.5);
                (rf - (rf * rf - df * df).max(0.).sqrt()).round() as u32
            };
            self.rect(x + inset, y + i, w.saturating_sub(2 * inset), 1, c)
        }
    }
    /// Rounded panel with a one pixel border.
    pub fn boxed(&mut self, [x, y, w, h]: [u32; 4], r: u32, fill: Rgb, border: Rgb) {
        if w < 2 || h < 2 {
            return;
        }
        self.round(x, y, w, h, r, border);
        self.round(x + 1, y + 1, w - 2, h - 2, r.saturating_sub(1), fill)
    }
    /// A floating panel with a two-layer drop shadow.
    pub fn panel(&mut self, area: [u32; 4], r: u32, fill: Rgb, border: Rgb, dark: bool) {
        let [x, y, w, h] = area;
        let s = (self.dpi.max(1.)).round() as u32;
        let (c, a) = if dark {
            ([0; 3], 60)
        } else {
            ([60, 70, 90], 34)
        };
        // Keep the full shadow around the rounded corners. Between them
        // only the strip past the right edge survives the opaque fill.
        let cap = r.min(h / 2);
        for (dx, dy, alpha) in [(s, 2 * s, a), (2 * s, 4 * s, a / 2)] {
            let top = cap.saturating_sub(dy);
            let bottom = h.saturating_sub(cap + dy);
            self.blend(x + dx, y + dy, w, top, c, alpha);
            self.blend(
                x + w.max(dx),
                y + dy + top,
                w.min(dx),
                bottom - top,
                c,
                alpha,
            );
            self.blend(x + dx, y + dy + bottom, w, h - bottom, c, alpha);
        }
        self.boxed(area, r, fill, border)
    }
    pub fn dot(&mut self, cx: u32, cy: u32, r: u32, c: Rgb) {
        self.round(
            cx.saturating_sub(r),
            cy.saturating_sub(r),
            2 * r,
            2 * r,
            r,
            c,
        )
    }
    fn plot(&mut self, x: u32, y: u32, t: u32, c: Rgb) {
        self.rect(x, y, t, t, c)
    }
    /// A small "×" drawn without relying on the terminal font.
    pub fn cross(&mut self, cx: u32, cy: u32, s: u32, c: Rgb) {
        let t = (self.dpi.round() as u32).max(1);
        let (x, y) = (cx.saturating_sub(s / 2), cy.saturating_sub(s / 2));
        for i in 0..s {
            self.plot(x + i, y + i, t, c);
            self.plot(x + i, y + s - 1 - i, t, c);
        }
    }
    pub fn plus(&mut self, cx: u32, cy: u32, s: u32, c: Rgb) {
        let t = (self.dpi.round() as u32).max(1);
        self.rect(cx.saturating_sub(s / 2), cy.saturating_sub(t / 2), s, t, c);
        self.rect(cx.saturating_sub(t / 2), cy.saturating_sub(s / 2), t, s, c)
    }
    pub fn check(&mut self, x: u32, y: u32, s: u32, c: Rgb) {
        let t = (self.dpi.round() as u32).max(1) + 1;
        let k = s / 3;
        for i in 0..=k {
            self.plot(x + i, y + s / 2 + i, t, c)
        }
        for i in 0..=(s - k) {
            self.plot(x + k + i, (y + s / 2 + k).saturating_sub(i), t, c)
        }
    }
    /// Chevron pointing up or down, used by the find box.
    pub fn chevron(&mut self, cx: u32, cy: u32, s: u32, up: bool, c: Rgb) {
        let t = (self.dpi.round() as u32).max(1) + 1;
        let half = s / 2;
        for i in 0..=half {
            let dy = if up { half - i } else { i };
            let y = (cy + dy).saturating_sub(half / 2);
            self.plot(cx.saturating_sub(half) + i, y, t, c);
            self.plot(cx + half - i, y, t, c);
        }
    }
    pub fn hamburger(&mut self, cx: u32, cy: u32, w: u32, c: Rgb) {
        let gap = (w / 3).max(2);
        let t = (self.dpi.round() as u32).max(1) + 1;
        for i in 0..3 {
            self.rect(
                cx.saturating_sub(w / 2),
                (cy + i * gap).saturating_sub(gap),
                w,
                t,
                c,
            )
        }
    }
    /// Draw text one character per cell, so its width is exactly `cells(s) * cw`
    /// and a caret or right alignment computed from cells lines up with it.
    pub fn grid(&mut self, x: u32, y: u32, h: u32, s: &str, c: Rgb) {
        let y = y + h.saturating_sub(self.ch) / 2;
        let mut col = 0;
        for cluster in s.graphemes(true) {
            self.text(x + col * self.cw, y, cluster, c);
            col += cells(cluster);
        }
    }
    /// Draw text vertically centered in a row of height `h`.
    pub fn label(&mut self, x: u32, y: u32, h: u32, s: &str, c: Rgb) {
        if self.font.letter_spacing != 0 {
            return self.grid(x, y, h, s, c);
        }
        self.text(x, y + h.saturating_sub(self.ch) / 2, s, c)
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
            let fs = self.fonts.system();
            let size = font_px(self.font, self.dpi);
            let mut b = Buffer::new(fs, Metrics::new(size, self.ch as f32));
            b.set_size(fs, Some(self.width as f32), Some(self.ch as f32));
            fonts::shape(fs, &mut b, self.font, self.lang, &key.0, bold);
            let mut dots = vec![];
            b.draw(
                fs,
                &mut SwashCache::new(),
                Color::rgb(255, 255, 255),
                |x, y, _, _, v| dots.push((x, y, v.a())),
            );
            // Confine a terminal cluster or a two-column ligature to its cells.
            // A narrower grid must not paint over the next cell's background.
            if let cols @ 1..=2 = cells(&key.0) {
                let width = (cols * self.cw) as i32;
                let offset = if self.font.letter_spacing != 0 {
                    b.layout_runs()
                        .next()
                        .map_or(0, |run| (width - run.line_w.round() as i32) / 2)
                } else {
                    0
                };
                dots.retain_mut(|(dx, _, _)| {
                    *dx += offset;
                    (0..width).contains(dx)
                });
            }
            let bytes = dots.capacity() * size_of::<(i32, i32, u8)>() + key.0.capacity() + 96;
            if self.fonts.used + bytes > 64 << 20 || self.fonts.cache.len() >= 8192 {
                self.fonts.clear()
            }
            self.fonts.used += bytes;
            self.fonts.high = self.fonts.high.max(self.fonts.used);
            self.fonts.cache.insert(key.clone(), dots);
            self.fonts.high_entries = self.fonts.high_entries.max(self.fonts.cache.len());
        }
        let c = self.channels(c);
        let dots = &self.fonts.cache[&key];
        if let Some(rows) = &self.fonts.rows
            && dots.iter().any(|&(dx, dy, _)| {
                x.wrapping_add_signed(dx) < rows.right
                    && (rows.top..rows.bottom).contains(&y.wrapping_add_signed(dy))
            })
        {
            self.fonts.rows = None;
        }
        for &(dx, dy, a) in dots {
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
fn marked_text_is_readable_in_every_pair_of_schemes() {
    assert!((contrast([0; 3], [255; 3]) - 21.).abs() < 0.01);
    assert_eq!(contrast([9; 3], [9; 3]), 1.);
    let readable = |mark, colors: &config::Colors| {
        for text in colors.ansi.into_iter().chain([colors.foreground]) {
            let shown = readable_on(mark, text, [colors.foreground, colors.background]);
            assert!(contrast(shown, mark) >= READABLE, "{shown:?} on {mark:?}");
            if contrast(text, mark) >= READABLE {
                assert_eq!(shown, text);
            }
        }
    };
    for ui in aconsole::scheme::SCHEMES {
        let mark = Theme::automatic(ui.id, None, None).mark;
        for terminal in aconsole::scheme::SCHEMES {
            readable(mark, &terminal.colors);
        }
    }
    // A custom mark can be too close to both terminal colors.
    let flat = config::Colors {
        foreground: [120; 3],
        background: [110; 3],
        ..aconsole::scheme::SCHEMES[0].colors
    };
    for mark in [[118; 3], [0; 3], [255; 3], [255, 0, 0]] {
        readable(mark, &flat);
    }
}
#[test]
fn secondary_and_highlighted_text_is_readable_in_every_scheme() {
    for s in aconsole::scheme::SCHEMES {
        let t = Theme::automatic(s.id, None, None);
        for surface in [t.bg, t.bar, t.raised] {
            assert!(contrast(t.muted, surface) >= READABLE, "{} {t:?}", s.id);
        }
        assert!(contrast(t.muted, t.bg) < contrast(t.fg, t.bg));
        assert!(contrast(t.fg, t.selection) >= READABLE, "{} {t:?}", s.id);
    }
    // Schemes that were already readable keep their softer tone.
    let t = Theme::automatic("aconsole-dark", None, None);
    assert_eq!(t.muted, mix(t.bg, t.fg, 0.62));
    // Low-contrast overrides fall back to the text color itself.
    let t = Theme::automatic("aconsole-dark", Some([90; 3]), Some([60; 3]));
    assert_eq!(t.muted, t.fg);
}
#[test]
fn light_interface_ignores_terminal_overrides() {
    let base = "[ui]\ntheme='aconsole-light'";
    let light = Theme::new(&config::Config::parse(base).unwrap().ui);
    let terminal = aconsole::scheme::get("high-contrast-dark").unwrap().colors;
    let overrides = toml::to_string(&terminal).unwrap();
    let c = config::Config::parse(&format!("{base}\n[colors]\n{overrides}")).unwrap();
    assert_eq!(c.colors, terminal);
    assert_eq!(Theme::new(&c.ui), light);
    assert!(!light.dark);
}
#[test]
fn interface_overrides_drive_automatic_colors_and_mode() {
    let mut ui = config::Config::safe().ui;
    ui.theme = "aconsole-dark".into();
    let dark = Theme::new(&ui);
    assert!(dark.dark && luma(dark.raised) > luma(dark.bg));
    ui.colors.background = Some([250; 3]);
    ui.colors.foreground = Some([30; 3]);
    let light = Theme::new(&ui);
    assert!(!light.dark && luma(light.muted) < luma(light.bg));
    assert_eq!(light.bar, mix([250; 3], [30; 3], 0.07));
    assert_eq!(light.accent, dark.accent);
    ui.colors.bar = Some([1, 2, 3]);
    ui.colors.accent = Some([200, 100, 0]);
    let custom = Theme::new(&ui);
    assert_eq!((custom.bar, custom.accent), ([1, 2, 3], [200, 100, 0]));
    assert_eq!(custom.raised, light.raised);
    assert_eq!(custom.danger, light.danger);
}
#[test]
fn ellipsis_fits_cell_width() {
    assert_eq!(ellipsize("abcdef", 4), "abc…");
    assert_eq!(ellipsize("繁體中文", 5), "繁體…");
    assert_eq!(ellipsize("ab", 4), "ab");
}
#[test]
fn scale() {
    let f = aconsole::config::Config::safe().font;
    let mut fonts = Fonts::default();
    assert!(fonts.metrics(&f, 2.).0 > fonts.metrics(&f, 1.).0);
}
#[test]
fn truecolor() {
    use alacritty_terminal::vte::ansi::{Color, Rgb};
    let mut p = aconsole::config::Config::safe().colors;
    p.ansi[1] = [8, 7, 6];
    assert_eq!(rgb(Color::Indexed(1), &p), [8, 7, 6]);
    assert_eq!(rgb(Color::Spec(Rgb { r: 1, g: 2, b: 3 }), &p), [1, 2, 3]);
}

#[test]
fn clipped_fill_preserves_neighbouring_pixels_and_row_stride() {
    let config = config::Config::safe();
    for bgra in [true, false] {
        let mut buf = [7; 13 * 3 * 4];
        let mut canvas = Canvas {
            buf: &mut buf,
            bgra,
            width: 13,
            height: 3,
            cw: 1,
            ch: 1,
            dpi: 1.0,
            font: &config.font,
            lang: Lang(false),
            fonts: &mut Fonts::default(),
        };
        canvas.rect(2, 1, u32::MAX, u32::MAX, [1, 2, 3]);
        canvas.rect(1, 1, 0, 1, [0; 3]);
        canvas.rect(13, 1, 1, 1, [0; 3]);
        let color = if bgra { [3, 2, 1, 255] } else { [1, 2, 3, 255] };
        for (i, pixel) in buf.chunks_exact(4).enumerate() {
            assert_eq!(pixel, if i < 13 || i % 13 < 2 { [7; 4] } else { color });
        }
    }
}

#[test]
fn panel_matches_full_shadow_even_at_clipped_corners() {
    let config = config::Config::safe();
    let mut fonts = Fonts::default();
    for (area, radius) in [
        ([2, 3, 40, 35], 7),
        ([24, 30, 40, 30], 3),
        ([0, 0, 12, 18], 0),
        ([4, 8, 19, 9], 12),
        ([1, 1, 1, 30], 2),
        ([4, 1, 16, 1], 1),
    ] {
        for (bgra, dark, dpi) in [(true, true, 1.), (false, false, 1.5), (true, false, 3.)] {
            let mut frames = [[123; 48 * 48 * 4]; 2];
            for (i, buf) in frames.iter_mut().enumerate() {
                let mut canvas = Canvas {
                    buf,
                    bgra,
                    width: 48,
                    height: 48,
                    cw: 1,
                    ch: 1,
                    dpi,
                    font: &config.font,
                    lang: Lang(false),
                    fonts: &mut fonts,
                };
                let fill = [17, 61, 110];
                let border = [22, 33, 44];
                if i == 0 {
                    let [x, y, w, h] = area;
                    let s = dpi.round() as u32;
                    let (c, a) = if dark {
                        ([0; 3], 60)
                    } else {
                        ([60, 70, 90], 34)
                    };
                    canvas.blend(x + s, y + 2 * s, w, h, c, a);
                    canvas.blend(x + 2 * s, y + 4 * s, w, h, c, a / 2);
                    canvas.boxed(area, radius, fill, border);
                } else {
                    canvas.panel(area, radius, fill, border, dark);
                }
            }
            assert!(frames[0] == frames[1], "{area:?}, {radius}, {dpi}");
        }
    }
}

#[test]
fn dib_and_texture_colors_agree_after_blending() {
    let config = config::Config::safe();
    let mut fonts = Fonts::default();
    let mut frames = [[0u8; 8]; 2];
    for (i, buf) in frames.iter_mut().enumerate() {
        let mut canvas = Canvas {
            buf,
            bgra: i == 1,
            width: 2,
            height: 1,
            cw: 1,
            ch: 1,
            dpi: 1.0,
            font: &config.font,
            lang: Lang(false),
            fonts: &mut fonts,
        };
        canvas.rect(0, 0, 2, 1, [21, 36, 55]);
        canvas.blend(1, 0, 1, 1, [240, 110, 90], 100);
    }
    assert_eq!(&frames[0][..4], &[21, 36, 55, 255]);
    for pixel in frames[1].chunks_exact_mut(4) {
        pixel.swap(0, 2);
    }
    assert_eq!(frames[0], frames[1]);
}

/// Plain rows above the cursor, backed by the retained BGRA canvas.
/// Store only the cell bytes, never an extra image or scrollback.
pub struct Rows {
    width: u32,
    // The retained scanlines include the left padding. Its outer strip is
    // repainted every frame, but must be cleared when the border disappears.
    border: u32,
    top: u32,
    bottom: u32,
    right: u32,
    cols: usize,
    colors: [Rgb; 2],
    text: Vec<u8>,
}

impl Canvas<'_> {
    pub fn plain_rows(
        &self,
        screen: &aconsole::terminal::Screen,
        (x, y): (u32, u32),
        colors: &config::Colors,
        border: u32,
    ) -> Option<Rows> {
        use alacritty_terminal::{
            grid::Dimensions,
            vte::ansi::{
                Color::Named,
                NamedColor::{Background, Foreground},
            },
        };
        let grid = screen.term.grid();
        let cols = grid.columns();
        let lines = grid.screen_lines();
        if lines < 2 || cols == 0 {
            return None;
        }
        let right = x + self.cw * cols as u32;
        let bottom = y + self.ch * (lines - 1) as u32;
        if grid.display_offset() != 0
            || grid.cursor.point.line.0 != lines as i32 - 1
            || self.font.ligatures
            || right > self.width
            || bottom > self.height
        {
            return None;
        }
        let mut text = Vec::with_capacity(cols * lines);
        let mut checked = [false; 128];
        for item in grid.display_iter() {
            let cell = item.cell;
            if !cell.flags.is_empty()
                || cell.extra.is_some()
                || cell.fg != Named(Foreground)
                || cell.bg != Named(Background)
                || !(cell.c.is_ascii_graphic() || cell.c == ' ')
            {
                return None;
            }
            let ch = cell.c as usize;
            if cell.c != ' ' && !checked[ch] {
                // A glyph crossing a row boundary would affect its neighbours.
                // Fall back to a full paint until the mask is available.
                let mask = self.fonts.cache.get(&(cell.c.to_string(), false))?;
                if mask.iter().any(|&(dx, dy, _)| {
                    dy < 0 || dy >= self.ch as i32 || dx < -(x as i32) || dx >= 2 * self.cw as i32
                }) {
                    return None;
                }
                checked[ch] = true;
            }
            if item.point.column.0 == cols - 1 && cell.c != ' ' {
                return None;
            }
            text.push(ch as u8);
        }
        text.truncate(cols * (lines - 1));
        Some(Rows {
            width: self.width,
            border,
            top: y,
            bottom,
            right,
            cols,
            colors: [colors.foreground, colors.background],
            text,
        })
    }

    pub fn prepare(&mut self, next: Option<&Rows>, bg: Rgb) -> usize {
        #[cfg(test)]
        {
            self.fonts.reused = 0;
        }
        let old = self.fonts.rows.take();
        if let (Some(a), Some(b)) = (old, next)
            && a.width == b.width
            && a.border == b.border
            && a.top == b.top
            && a.bottom == b.bottom
            && a.cols == b.cols
            && a.right == b.right
            && a.colors == b.colors
            && a.text.len() == b.text.len()
        {
            let n = a.text.len() / a.cols;
            // Bound the search even for repetitive text on a huge display.
            for delta in 0..n.min(16) {
                if a.text[delta * a.cols..] != b.text[..(n - delta) * a.cols] {
                    continue;
                }
                let stride = self.width as usize * 4;
                let shift = delta * self.ch as usize;
                let end = a.bottom - shift as u32;
                if shift > 0 {
                    for line in a.top as usize..end as usize {
                        let src = (line + shift) * stride;
                        self.buf
                            .copy_within(src..src + a.right as usize * 4, line * stride);
                    }
                }
                self.rect(0, 0, self.width, a.top, bg);
                self.rect(a.right, a.top, self.width - a.right, end - a.top, bg);
                self.rect(0, end, self.width, self.height - end, bg);
                #[cfg(test)]
                {
                    self.fonts.reused = n - delta;
                }
                return n - delta;
            }
        }
        self.rect(0, 0, self.width, self.height, bg);
        0
    }
}

#[test]
fn cache_eviction_repaints_wide_glyphs() {
    let config = config::Config::safe();
    let mut fonts = Fonts::default();
    let mut frames = [[0u8; 64 * 32 * 4]; 2];
    for (index, buf) in frames.iter_mut().enumerate() {
        if index == 1 {
            fonts.cache.clear();
            fonts.used = 64 << 20;
        }
        let mut canvas = Canvas {
            buf,
            bgra: true,
            width: 64,
            height: 32,
            cw: 12,
            ch: 24,
            dpi: 1.,
            font: &config.font,
            lang: Lang(true),
            fonts: &mut fonts,
        };
        canvas.rect(0, 0, 64, 32, [21, 36, 55]);
        canvas.text(0, 0, "寬", [200, 210, 220]);
        canvas.text(24, 0, "Z", [251; 3]);
    }
    assert_eq!(fonts.evictions, 1);
    assert_eq!(fonts.high_entries, 2);
    assert!(fonts.used > 0 && fonts.used < 64 << 20);
    assert!(frames[0] == frames[1]);
}
