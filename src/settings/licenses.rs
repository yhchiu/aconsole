use super::Lang;
use egui::{Button, ScrollArea, Ui};

const GPL: &str = include_str!("../../LICENSE");
static COMPONENTS: &[Component] = include!(concat!(env!("OUT_DIR"), "/licenses.rs"));

struct Component {
    name: &'static str,
    version: &'static str,
    license: &'static str,
    texts: &'static [&'static str],
}

impl Component {
    fn title(&self) -> String {
        if self.version.is_empty() {
            self.name.to_owned()
        } else {
            format!("{} {}", self.name, self.version)
        }
    }
}

// Split without allocating a glyph layout for the entire license. The viewer
// uses a fixed-width font and only sends visible rows to egui.
fn rows<'a>(texts: &[&'a str], columns: usize) -> Vec<&'a str> {
    let columns = columns.max(4);
    let mut rows = Vec::new();
    for text in texts {
        if !rows.is_empty() {
            rows.push("");
        }
        for mut line in text.lines() {
            while line.len() > columns {
                // A UTF-8 byte budget is conservative for non-ASCII characters.
                let end = line.floor_char_boundary(columns);
                let cut = line[..end].rfind(' ').map_or(end, |space| space + 1);
                rows.push(&line[..cut]);
                line = &line[cut..];
            }
            rows.push(line);
        }
    }
    rows
}

#[derive(Default, PartialEq)]
enum View {
    #[default]
    Overview,
    Gpl,
    ThirdParty,
}

#[derive(Default)]
pub(super) struct About {
    view: View,
    selected: usize,
}

impl About {
    pub(super) fn show_overview(&mut self) -> bool {
        std::mem::take(&mut self.view) != View::Overview
    }

    pub(super) fn show(&mut self, ui: &mut Ui, l: Lang) {
        let third_party = l.tr("Third-party licenses", "第三方元件與字型授權");
        let was_overview = self.view == View::Overview;
        if !was_overview {
            ui.horizontal_wrapped(|ui| {
                if ui.button(l.tr("Back to About", "返回關於")).clicked() {
                    self.view = View::Overview;
                }
                ui.selectable_value(
                    &mut self.view,
                    View::Gpl,
                    l.tr("aconsole license", "aconsole 授權"),
                );
                ui.selectable_value(&mut self.view, View::ThirdParty, third_party);
            });
        }
        match self.view {
            View::Overview => {
                ui.strong(concat!(
                    "aconsole ",
                    env!("CARGO_PKG_VERSION"),
                    "  ·  ",
                    env!("CARGO_PKG_LICENSE")
                ));
                ui.label("Copyright (C) Yu-Hsiung Chiu");
                ui.label(l.tr(
                    "You may modify and redistribute aconsole under GNU GPL version 3 only. It comes without warranty.",
                    "您可依 GNU GPL 第 3 版（僅限此版本）修改及散布 aconsole。本軟體不提供任何擔保。",
                ));
                ui.add_space(8.);
                ui.horizontal_wrapped(|ui| {
                    if ui.button(l.tr("View license", "檢視授權條款")).clicked() {
                        self.view = View::Gpl;
                    }
                    if ui.button(third_party).clicked() {
                        self.view = View::ThirdParty;
                    }
                });
            }
            View::Gpl => Self::texts(ui, None, &[GPL]),
            View::ThirdParty => {
                ui.separator();
                self.components(ui);
            }
        }
        if was_overview != (self.view == View::Overview) {
            // The overview and the readers have different navigation controls.
            ui.ctx().request_discard("About navigation changed");
        }
    }

    fn texts(ui: &mut Ui, index: Option<usize>, texts: &[&str]) {
        ui.separator();
        let font = egui::FontId::monospace(13.);
        let (width, height) = ui.fonts_mut(|f| (f.glyph_width(&font, 'M'), f.row_height(&font)));
        let lines = rows(texts, ((ui.available_width() - 10.) / width) as usize);
        ui.spacing_mut().item_spacing.y = 1.;
        ScrollArea::vertical()
            .id_salt(("license", index))
            .auto_shrink([false, false])
            .show_rows(ui, height, lines.len(), |ui, visible| {
                for &line in &lines[visible] {
                    let text = egui::RichText::new(line).font(font.clone());
                    ui.add(egui::Label::new(text).extend().selectable(true));
                }
            });
    }

    fn components(&mut self, ui: &mut Ui) {
        let size = ui.available_size();
        if size.x < 500. {
            self.tabs(ui, size.y * 0.32);
            ui.separator();
            self.current(ui);
        } else {
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width((size.x * 0.30).min(280.));
                    self.tabs(ui, size.y);
                });
                ui.separator();
                ui.vertical(|ui| self.current(ui));
            });
        }
    }

    fn tabs(&mut self, ui: &mut Ui, max_height: f32) {
        let height = 30.;
        ScrollArea::vertical()
            .id_salt("components")
            .max_height(max_height)
            .auto_shrink([false, false])
            .show_rows(ui, height, COMPONENTS.len(), |ui, rows| {
                for index in rows {
                    let title = COMPONENTS[index].title();
                    let button = Button::selectable(self.selected == index, &title)
                        .min_size(egui::vec2(ui.available_width(), height))
                        .truncate();
                    if ui.add(button).on_hover_text(title).clicked() {
                        self.selected = index;
                    }
                }
            });
    }

    fn current(&self, ui: &mut Ui) {
        let component = &COMPONENTS[self.selected];
        ui.strong(component.title());
        ui.label(component.license);
        Self::texts(ui, Some(self.selected), component.texts);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, FullOutput, Pos2, RawInput, Rect, Shape};
    use std::collections::HashSet;

    #[test]
    fn each_package_version_and_bundled_font_has_a_distinct_tab_with_notices() {
        assert_eq!(env!("CARGO_PKG_LICENSE"), "GPL-3.0-only");
        assert!(
            COMPONENTS
                .iter()
                .map(|c| (c.name.to_ascii_lowercase(), c.version))
                .is_sorted()
        );
        let mut titles = HashSet::new();
        for c in COMPONENTS {
            assert!(titles.insert(c.title()));
            assert_ne!(c.name, "aconsole");
            assert!(!c.license.is_empty() && !c.texts.is_empty());
            assert!(c.texts.iter().all(|t| !t.trim().is_empty()));
        }
        for name in [
            "alacritty_terminal",
            "wgpu-hal",
            "epaint_default_fonts",
            "JetBrains Mono NL",
            "Hack",
            "Noto Emoji",
            "Ubuntu Light",
            "emoji-icon-font",
        ] {
            assert!(COMPONENTS.iter().any(|c| c.name == name), "{name}");
        }
        let jetbrains = COMPONENTS
            .iter()
            .find(|c| c.name == "JetBrains Mono NL")
            .unwrap();
        assert!(jetbrains.texts[0].contains("The JetBrains Mono Project Authors"));
    }

    #[test]
    fn narrow_rows_preserve_words_unicode_and_long_urls() {
        let line = "Copyright © 授權 https://licenses.example/terms";
        for cols in [0, 6, 17, 80] {
            let parts = rows(&[line], cols);
            assert_eq!(parts.concat(), line);
            assert!(parts.iter().all(|p| p.len() <= cols.max(4)));
        }
        assert_eq!(rows(&["A B C", "D"], 4), ["A B ", "C", "", "D"]);
    }

    fn position(out: &FullOutput, needle: &str) -> Option<Pos2> {
        out.shapes.iter().find_map(|s| match &s.shape {
            Shape::Text(t) if t.galley.text().contains(needle) => {
                Some(t.visual_bounding_rect().center())
            }
            _ => None,
        })
    }

    #[test]
    fn about_opens_only_the_requested_license_in_both_layouts() {
        for (width, l) in [(770., Lang(false)), (430., Lang(true))] {
            let ctx = egui::Context::default();
            let mut page = About::default();
            let render = |page: &mut About, events| {
                let input = RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(width, 510.))),
                    events,
                    ..Default::default()
                };
                ctx.run(input, |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| page.show(ui, l));
                })
            };
            let out = render(&mut page, vec![]);
            assert!(position(&out, concat!("aconsole ", env!("CARGO_PKG_VERSION"))).is_some());
            assert!(position(&out, "GPL-3.0-only").is_some());
            assert!(position(&out, l.tr("without warranty", "不提供任何擔保")).is_some());
            assert!(position(&out, "GNU GENERAL PUBLIC LICENSE").is_none());
            assert!(position(&out, "ab_glyph_rasterizer").is_none());
            let click = |out: &FullOutput, label: &str| {
                let pos = position(out, label).unwrap();
                let button = |pressed| Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                };
                vec![Event::PointerMoved(pos), button(true), button(false)]
            };
            let back = l.tr("Back to About", "返回關於");
            let third_party = l.tr("Third-party licenses", "第三方元件與字型授權");
            assert!(position(&out, "Copyright (C) Yu-Hsiung Chiu").is_some());
            let out = render(&mut page, click(&out, l.tr("View license", "檢視授權條款")));
            assert!(position(&out, "GNU GENERAL PUBLIC LICENSE").is_some());
            assert!(position(&out, "ab_glyph_rasterizer").is_none());
            let out = render(&mut page, click(&out, back));
            assert!(position(&out, "GNU GENERAL PUBLIC LICENSE").is_none());
            let out = render(&mut page, click(&out, third_party));
            assert!(position(&out, "GNU GENERAL PUBLIC LICENSE").is_none());
            let out = render(&mut page, click(&out, "ab_glyph_rasterizer"));
            assert_eq!(COMPONENTS[page.selected].name, "ab_glyph_rasterizer");
            assert!(position(&out, "Apache License").is_some());
            assert!(position(&out, "Copyright 2020 The JetBrains").is_none());
            page.selected = COMPONENTS
                .iter()
                .position(|c| c.name == "JetBrains Mono NL")
                .unwrap();
            let out = render(&mut page, vec![]);
            assert!(position(&out, "Copyright 2020 The JetBrains").is_some());
            assert!(position(&out, "Apache License").is_none());
            let out = render(
                &mut page,
                click(&out, l.tr("aconsole license", "aconsole 授權")),
            );
            assert!(position(&out, "GNU GENERAL PUBLIC LICENSE").is_some());
            assert!(position(&out, "Copyright 2020 The JetBrains").is_none());
            let out = render(&mut page, click(&out, third_party));
            assert!(position(&out, "Copyright 2020 The JetBrains").is_some());
            assert!(page.show_overview());
            let out = render(&mut page, vec![]);
            assert!(position(&out, "GPL-3.0-only").is_some());
            assert!(position(&out, "Copyright 2020 The JetBrains").is_none());
            let out = render(&mut page, click(&out, third_party));
            assert!(position(&out, "Copyright 2020 The JetBrains").is_some());
            let out = render(&mut page, click(&out, back));
            assert!(position(&out, "GPL-3.0-only").is_some());
        }
    }
}
