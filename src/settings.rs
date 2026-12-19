use super::*;
mod window;
pub use window::run;
mod form;
mod process;
pub use process::Editor;
mod preview;
use egui_wgpu::{Renderer, ScreenDescriptor};
use form::{Action, Form};
use pixels::wgpu;

pub struct Settings {
    pub form: Form,
    path: PathBuf,
    c: Config,
    lang: Lang,
    fonts: Fonts,
    clipboard: Option<arboard::Clipboard>,
    dirty: bool,
    graphics: Option<Graphics>,
    repaint: Option<Instant>,
}

struct Graphics {
    input: egui_winit::State,
    renderer: Renderer,
    theme: Option<Theme>,
}
/// Use the same interface colors as the tabs, menus and dialogs.
fn apply_theme(ctx: &egui::Context, t: &Theme) {
    use egui::{Color32, Stroke};
    let c = |v: Rgb| Color32::from_rgb(v[0], v[1], v[2]);
    ctx.set_visuals(if t.dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    });
    ctx.style_mut(|style| {
        let v = &mut style.visuals;
        v.panel_fill = c(t.bar);
        v.window_fill = c(t.raised);
        v.faint_bg_color = c(mix(t.bar, t.fg, 0.04));
        v.extreme_bg_color = c(t.bg);
        v.code_bg_color = c(t.bg);
        v.window_stroke = Stroke::new(1.0_f32, c(t.border));
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, c(t.border));
        v.widgets.noninteractive.fg_stroke.color = c(mix(t.bar, t.fg, 0.85));
        v.widgets.inactive.weak_bg_fill = c(t.raised);
        v.widgets.inactive.bg_fill = c(t.raised);
        v.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, c(t.border));
        v.widgets.inactive.fg_stroke.color = c(t.fg);
        v.widgets.hovered.weak_bg_fill = c(t.hover);
        v.widgets.hovered.bg_fill = c(t.hover);
        v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, c(t.accent));
        v.widgets.active.weak_bg_fill = c(t.selection);
        v.widgets.active.bg_fill = c(t.selection);
        v.widgets.open.weak_bg_fill = c(t.hover);
        v.selection.bg_fill = c(t.selection);
        v.selection.stroke = Stroke::new(1.0_f32, c(t.fg));
        v.hyperlink_color = c(t.accent);
        v.warn_fg_color = c(t.warn);
        v.error_fg_color = c(t.danger);
        for w in [
            &mut v.widgets.noninteractive,
            &mut v.widgets.inactive,
            &mut v.widgets.hovered,
            &mut v.widgets.active,
            &mut v.widgets.open,
        ] {
            w.corner_radius = egui::CornerRadius::same(5);
        }
        v.window_corner_radius = egui::CornerRadius::same(8);
    });
}

impl Graphics {
    fn new(window: &Window, g: &Pixels, fonts: &mut Fonts) -> Self {
        let ctx = egui::Context::default();
        ctx.style_mut(|style| {
            use egui::TextStyle;
            style.spacing.button_padding = egui::vec2(9., 4.);
            style.spacing.interact_size.y = 24.;
            for (kind, font) in &mut style.text_styles {
                font.size = match kind {
                    TextStyle::Heading => 20.,
                    TextStyle::Small => 13.,
                    _ => 15.,
                };
            }
        });
        if let Some(data) = fonts.settings_font() {
            let mut defs = egui::FontDefinitions::default();
            defs.font_data.insert("cjk".into(), Arc::new(data));
            for family in defs.families.values_mut() {
                family.push("cjk".into());
            }
            ctx.set_fonts(defs);
        }
        let mut input = egui_winit::State::new(
            ctx,
            egui::ViewportId::ROOT,
            window,
            Some(window.scale_factor() as f32),
            None,
            Some(g.device().limits().max_texture_dimension_2d as usize),
        );
        input.egui_input_mut().focused = window.has_focus();
        input.set_allow_ime(true);
        let renderer = Renderer::new(g.device(), g.surface_texture_format(), Default::default());
        Self {
            input,
            renderer,
            theme: None,
        }
    }
    fn submit(
        &mut self,
        window: &Window,
        g: &Pixels,
        out: egui::FullOutput,
    ) -> Result<(), pixels::Error> {
        let size = window.inner_size();
        let screen = ScreenDescriptor {
            size_in_pixels: [size.width, size.height],
            pixels_per_point: out.pixels_per_point,
        };
        let jobs = self
            .input
            .egui_ctx()
            .tessellate(out.shapes, out.pixels_per_point);
        let renderer = &mut self.renderer;
        for (id, delta) in out.textures_delta.set {
            renderer.update_texture(g.device(), g.queue(), id, &delta);
        }
        let result = g.render_with(|encoder, view, _| {
            let extra = renderer.update_buffers(g.device(), g.queue(), encoder, &jobs, &screen);
            if !extra.is_empty() {
                g.queue().submit(extra);
            }
            let pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    resolve_target: None,
                    depth_slice: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            renderer.render(&mut pass.forget_lifetime(), &jobs, &screen);
            Ok(())
        });
        for id in out.textures_delta.free {
            renderer.free_texture(&id);
        }
        result?;
        self.input
            .handle_platform_output(window, out.platform_output);
        Ok(())
    }
}

impl Settings {
    pub fn new(path: PathBuf, c: Config, lang: Lang) -> Self {
        Self {
            form: Form::new(&path),
            path,
            c,
            lang,
            fonts: Fonts::default(),
            clipboard: None,
            graphics: None,
            repaint: None,
            dirty: true,
        }
    }

    fn clipboard(&mut self) -> Result<&mut arboard::Clipboard, arboard::Error> {
        if self.clipboard.is_none() {
            self.clipboard = Some(arboard::Clipboard::new()?);
        }
        Ok(self.clipboard.as_mut().unwrap())
    }

    fn paste(&mut self, text: Result<String, arboard::Error>) {
        let l = self.lang;
        match text {
            Ok(text) if text.len() > copy::LIMIT => {
                self.form.error = Some(l.tr("Paste exceeds 8 MiB", "貼上超過 8 MiB").into())
            }
            Ok(text) => {
                if let Some(gfx) = &mut self.graphics {
                    gfx.input
                        .egui_input_mut()
                        .events
                        .push(egui::Event::Paste(text));
                }
            }
            Err(_) => {
                self.form.error = Some(l.tr("Cannot read clipboard", "無法讀取剪貼簿").into())
            }
        }
        self.dirty = true;
    }

    fn event(&mut self, window: &Window, event: &WindowEvent, mods: Mods, focused: bool) -> bool {
        if let WindowEvent::KeyboardInput { event, .. } = event
            && event.state.is_pressed()
            && (mods.control_key() && input::name(event.physical_key) == "v"
                || mods.shift_key() && input::name(event.physical_key) == "insert")
        {
            if !event.repeat && focused {
                let text = self.clipboard().and_then(|cb| cb.get_text());
                self.paste(text);
            }
            return true;
        }
        if let Some(gfx) = &mut self.graphics {
            self.dirty |= gfx.input.on_window_event(window, event).repaint;
        }
        matches!(
            event,
            WindowEvent::KeyboardInput { .. }
                | WindowEvent::Ime(_)
                | WindowEvent::MouseInput { .. }
                | WindowEvent::MouseWheel { .. }
                | WindowEvent::CursorMoved { .. }
                | WindowEvent::Touch(_)
        )
    }
    fn tick(&mut self, next: &mut Option<Instant>) {
        if let Some(t) = self.repaint {
            if t <= Instant::now() {
                self.dirty = true;
                self.repaint = None;
            } else {
                *next = Some(next.map_or(t, |n| n.min(t)));
            }
        }
    }

    fn reset_gpu(&mut self) {
        self.graphics = None;
        self.repaint = None;
    }

    fn paint(
        &mut self,
        window: &Window,
        g: &Pixels,
        signal: &Signal,
    ) -> Result<Action, pixels::Error> {
        self.dirty = false;
        let theme = Theme::new(&self.c.ui);
        let gfx = self
            .graphics
            .get_or_insert_with(|| Graphics::new(window, g, &mut self.fonts));
        if gfx.theme != Some(theme) {
            apply_theme(gfx.input.egui_ctx(), &theme);
            gfx.theme = Some(theme);
        }
        let raw = gfx.input.take_egui_input(window);
        let l = self.lang;
        let mut action = Action::None;
        let mut out = gfx.input.egui_ctx().run(raw, |ctx| {
            let next = self.form.show(ctx, &self.c, &self.path, l);
            if !matches!(next, Action::None) {
                action = next;
            }
        });
        // Route explicit copies through the system clipboard exactly once.
        let mut copied = None;
        out.platform_output.commands.retain(|cmd| {
            if let egui::OutputCommand::CopyText(text) = cmd {
                copied = Some(if text.len() <= copy::LIMIT {
                    Ok(text.clone())
                } else {
                    Err(l.tr("Copy exceeds 8 MiB", "複製內容超過 8 MiB"))
                });
                false
            } else {
                true
            }
        });
        self.repaint =
            Instant::now().checked_add(out.viewport_output[&egui::ViewportId::ROOT].repaint_delay);
        gfx.submit(window, g, out)?;
        if signal.pending().is_some() {
            return Ok(Action::None);
        }
        self.dirty |= matches!(action, Action::Reload | Action::Save);
        if matches!(action, Action::Reload) {
            self.form.reload(&self.path, l);
        }
        if let Some(copy) = copied
            && let Err(e) = copy.and_then(|text| {
                self.clipboard()
                    .and_then(|cb| cb.set_text(text))
                    .map_err(|_| l.tr("Clipboard write failed", "剪貼簿寫入失敗"))
            })
        {
            self.form.error = Some(e.into());
            self.dirty = true;
        }
        Ok(action)
    }
}

#[test]
fn paste_limit_and_reset_keep_draft_without_terminal() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = Settings::new(dir.path().join("draft.toml"), Config::safe(), Lang(false));
    s.form.modify_for_test();
    s.paste(Ok("a".repeat(copy::LIMIT)));
    assert!(s.form.error.is_none());
    s.paste(Ok("a".repeat(copy::LIMIT + 1)));
    assert!(s.form.error.is_some());
    s.reset_gpu();
    s.form.assert_draft();
}

impl App {
    #[cfg(any(feature = "perf-probes", all(test, target_os = "linux")))]
    pub fn open_embedded(&mut self) {
        self.focus(false);
        self.reset_input(true);
        self.settings = Some(Box::new(Settings::new(
            self.path.clone(),
            self.c.clone(),
            self.lang,
        )));
        self.dirty = true;
    }
    fn dismiss_settings(&mut self) {
        self.settings = None;
        self.reset_input(true);
        if let Some(w) = &self.window {
            w.set_cursor(winit::window::CursorIcon::Default);
        }
        if self.focused {
            self.focus(true);
        }
        self.dirty = true;
    }
    pub fn settings_event(&mut self, event: &WindowEvent) -> bool {
        if self.settings.is_none() {
            return false;
        }
        match event {
            WindowEvent::CloseRequested => {
                self.dismiss_settings();
                return true;
            }
            WindowEvent::RedrawRequested => return false,
            _ => {}
        }
        let s = self.settings.as_mut().unwrap();
        let handled = s.event(
            self.window.as_ref().unwrap(),
            event,
            self.mods,
            self.focused,
        );
        self.dirty |= s.dirty;
        handled
    }
    pub fn settings_tick(&mut self, next: &mut Option<Instant>) {
        if let Some(s) = &mut self.settings {
            s.tick(next);
            self.dirty |= s.dirty;
        }
    }
    pub fn reset_settings_gpu(&mut self) {
        if let Some(s) = &mut self.settings {
            s.reset_gpu();
        }
    }
    pub fn paint_settings(&mut self, window: &Window, g: &Pixels) -> Result<(), pixels::Error> {
        let s = self.settings.as_mut().unwrap();
        let action = s.paint(window, g, &self.signal)?;
        self.dirty |= s.dirty;
        if self.bench && self.signal.pending().is_none() {
            println!("settings_frame");
        }
        match action {
            Action::Cancel => self.dismiss_settings(),
            Action::Save => {
                if let Some(c) = s.form.save(s.lang) {
                    self.dismiss_settings();
                    self.apply_config(c);
                    self.watch_config();
                    self.toast_as(self.lang.tr("Settings saved", "設定已儲存"), Tone::Done);
                }
            }
            _ => (),
        }
        Ok(())
    }
}
