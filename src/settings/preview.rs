//! A sample session using the draft colors, independent of the running shell.
use super::{Lang, Rgb, Theme, config};
use egui::{
    Align2, Color32, CornerRadius, FontId, Painter, Rect, Stroke, StrokeKind, Ui, pos2, vec2,
};

fn rgb([r, g, b]: Rgb) -> Color32 {
    Color32::from_rgb(r, g, b)
}

pub(super) fn show(
    ui: &mut Ui,
    theme: &Theme,
    colors: &config::Colors,
    border: Option<Rgb>,
    lang: Lang,
) {
    let size = vec2(ui.available_width(), 174.);
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let p = ui.painter_at(rect);
    let bar = Rect::from_min_size(rect.min, vec2(rect.width(), 34.));
    let body = Rect::from_min_max(bar.left_bottom(), rect.max);
    let corners = CornerRadius {
        nw: 0,
        ne: 0,
        sw: 5,
        se: 5,
    };
    p.rect_filled(body, corners, rgb(colors.background));
    tabs(&p, bar, theme, lang);
    terminal(&p, body, colors);
    if let Some(color) = border {
        p.rect_stroke(
            rect,
            5.,
            Stroke::new(1.0_f32, rgb(color)),
            StrokeKind::Inside,
        );
    }
}

fn tabs(p: &Painter, bar: Rect, theme: &Theme, lang: Lang) {
    let corners = CornerRadius {
        nw: 5,
        ne: 5,
        sw: 0,
        se: 0,
    };
    let width = (bar.width() * 0.32).clamp(136., 184.).min(bar.width());
    let active = Rect::from_min_size(bar.min, vec2(width, bar.height()));
    p.rect_filled(bar, corners, rgb(theme.bar));
    p.rect_filled(
        active,
        CornerRadius { ne: 0, ..corners },
        rgb(theme.active_tab_fill()),
    );
    let edge = |rect: Rect, height, color| {
        p.rect_filled(
            Rect::from_min_max(rect.left_bottom() - vec2(0., height), rect.max),
            0.,
            rgb(color),
        );
    };
    edge(bar, 1., theme.border);
    edge(active, 3., theme.accent);
    let label = |x, text: &str, color| {
        p.text(
            pos2(x, bar.center().y - 1.),
            Align2::LEFT_CENTER,
            text,
            FontId::proportional(15.),
            rgb(color),
        );
    };
    label(
        bar.left() + 12.,
        lang.tr("[1] Terminal", "[1] 終端機"),
        theme.fg,
    );
    label(active.right() - 23., "×", theme.muted);
    if bar.width() >= 2. * width + 58. {
        label(
            active.right() + 12.,
            lang.tr("[2] Logs", "[2] 紀錄"),
            theme.muted,
        );
        label(bar.left() + 2. * width + 8., "+", theme.muted);
    }
    if bar.width() >= width + 32. {
        for dy in [-5., 0., 5.] {
            p.hline(
                bar.right() - 25. ..=bar.right() - 11.,
                bar.center().y + dy,
                Stroke::new(1.5_f32, rgb(theme.muted)),
            );
        }
    }
}

fn terminal(p: &Painter, body: Rect, colors: &config::Colors) {
    let left = body.left() + 14.;
    let text = |x, y, s: &str, color| {
        p.text(
            pos2(x, y),
            Align2::LEFT_CENTER,
            s,
            FontId::monospace(15.),
            rgb(color),
        )
        .right()
    };
    let prompt = |y| {
        let x = text(left, y, "~/project", colors.ansi[4]);
        text(x, y, " $ ", colors.ansi[2])
    };
    let y = body.top() + 23.;
    text(prompt(y), y, "ls -F", colors.foreground);
    let output = y + 24.;
    let mut x = left;
    if body.width() >= 330. {
        x = text(x, output, "src/   ", colors.ansi[4]);
        x = text(x, output, "build*   ", colors.ansi[2]);
    }
    let file = p.layout_no_wrap(
        "README.md".into(),
        FontId::monospace(15.),
        rgb(colors.foreground),
    );
    let selection = Rect::from_min_size(pos2(x, output - file.size().y / 2.), file.size());
    p.rect_filled(selection, 0., rgb(colors.selection));
    p.galley(selection.min, file, rgb(colors.foreground));
    let cursor = Rect::from_min_size(pos2(prompt(y + 48.), y + 39.), vec2(9., 18.));
    p.rect_filled(cursor, 0., rgb(colors.foreground));

    // Keep the normal and bright ANSI colors visible even on narrow windows.
    let step = ((body.width() - 24.) / 16.).max(1.);
    for (i, color) in colors.ansi.iter().enumerate() {
        let origin = pos2(left + i as f32 * step, body.bottom() - 32.);
        let swatch = Rect::from_min_size(origin, vec2((step - 4.).max(1.), 16.));
        p.rect_filled(swatch, 2., rgb(*color));
    }
}

#[test]
fn preview_paints_both_palettes_at_wide_and_narrow_widths() {
    let c = config::Config::parse(
        "[ui.colors]\nbar=[30,50,70]\naccent=[125,145,165]\n[colors]\nbackground=[3,4,5]\nselection=[70,80,90]",
    ).unwrap();
    let theme = Theme::new(&c.ui);
    let ctx = egui::Context::default();
    for (width, lang) in [(640., Lang(true)), (240., Lang(false))] {
        let output = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.set_width(width);
                show(ui, &theme, &c.colors, Some([1, 2, 3]), lang);
            });
        });
        let fills: Vec<_> = output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Rect(r) => Some(r.fill),
                _ => None,
            })
            .collect();
        for color in [
            theme.bar,
            theme.active_tab_fill(),
            theme.accent,
            c.colors.background,
            c.colors.selection,
            c.colors.foreground,
        ]
        .into_iter()
        .chain(c.colors.ansi)
        {
            assert!(fills.contains(&rgb(color)), "missing {color:?} at {width}");
        }
    }
}
