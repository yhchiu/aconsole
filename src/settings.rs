use super::*;
mod form;
use egui_wgpu::{Renderer, ScreenDescriptor};
use form::{Action, Form};
use pixels::wgpu;

pub struct Settings {
    pub form: Form,
    graphics: Option<Graphics>,
    repaint: Option<Instant>,
}

struct Graphics {
    input: egui_winit::State,
    renderer: Renderer,
}

impl Graphics {
    fn new(window: &Window, g: &Pixels, fonts: &mut Fonts) -> Self {
        let ctx = egui::Context::default();
        ctx.set_visuals(egui::Visuals::dark());
        ctx.style_mut(|style| {
            use egui::{Color32, TextStyle};
            let v = &mut style.visuals;
            v.panel_fill = Color32::from_rgb(24, 31, 42);
            v.extreme_bg_color = Color32::from_rgb(12, 18, 28);
            v.widgets.noninteractive.fg_stroke.color = Color32::from_rgb(192, 205, 222);
            v.widgets.inactive.weak_bg_fill = Color32::from_rgb(48, 62, 82);
            v.selection.bg_fill = Color32::from_rgb(34, 88, 144);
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
        Self { input, renderer }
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

impl App {
    pub fn open_settings(&mut self) {
        self.focus(false);
        self.reset_input();
        self.settings = Some(Box::new(Settings {
            form: Form::new(&self.path),
            graphics: None,
            repaint: None,
        }));
        self.dirty = true;
    }
    fn dismiss_settings(&mut self) {
        self.settings = None;
        self.reset_input();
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
        let window = self.window.as_ref().unwrap().clone();
        if let WindowEvent::KeyboardInput { event, .. } = event
            && event.state.is_pressed()
            && (self.mods.control_key() && input::name(event.physical_key) == "v"
                || self.mods.shift_key() && input::name(event.physical_key) == "insert")
        {
            if !event.repeat && self.focused {
                let text = self.clipboard().and_then(|cb| cb.get_text());
                let s = self.settings.as_mut().unwrap();
                let l = self.lang;
                match text {
                    Ok(text) if text.len() > copy::LIMIT => {
                        s.form.error = Some(l.tr("Paste exceeds 8 MiB", "貼上超過 8 MiB").into())
                    }
                    Ok(text) => {
                        if let Some(gfx) = &mut s.graphics {
                            gfx.input
                                .egui_input_mut()
                                .events
                                .push(egui::Event::Paste(text));
                        }
                    }
                    Err(_) => {
                        s.form.error = Some(l.tr("Cannot read clipboard", "無法讀取剪貼簿").into())
                    }
                }
                self.dirty = true;
            }
            return true;
        }
        if let Some(gfx) = &mut self.settings.as_mut().unwrap().graphics {
            self.dirty |= gfx.input.on_window_event(&window, event).repaint;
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
    pub fn settings_tick(&mut self, next: &mut Option<Instant>) {
        if let Some(s) = &mut self.settings
            && let Some(t) = s.repaint
        {
            if t <= Instant::now() {
                self.dirty = true;
                s.repaint = None;
            } else {
                *next = Some(next.map_or(t, |n| n.min(t)));
            }
        }
    }
    pub fn reset_settings_gpu(&mut self) {
        if let Some(s) = &mut self.settings {
            s.graphics = None;
            s.repaint = None;
        }
    }
    pub fn paint_settings(&mut self, window: &Window, g: &Pixels) -> Result<(), pixels::Error> {
        let s = self.settings.as_mut().unwrap();
        let gfx = s
            .graphics
            .get_or_insert_with(|| Graphics::new(window, g, &mut self.fonts));
        let raw = gfx.input.take_egui_input(window);
        let l = self.lang;
        let mut action = Action::None;
        let mut out = gfx.input.egui_ctx().run(raw, |ctx| {
            let next = s.form.show(ctx, &self.c, &self.path, l);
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
        s.repaint =
            Instant::now().checked_add(out.viewport_output[&egui::ViewportId::ROOT].repaint_delay);
        gfx.submit(window, g, out)?;
        if self.signal.pending().is_some() {
            return Ok(());
        }
        if self.bench {
            println!("settings_frame");
        }
        match action {
            Action::None => (),
            Action::Cancel => self.dismiss_settings(),
            Action::Reload => {
                s.form.reload(&self.path, l);
                self.dirty = true;
            }
            Action::Save => {
                self.dirty = true;
                if let Some(c) = s.form.save(l) {
                    self.dismiss_settings();
                    self.apply_config(c);
                    self.watch_config();
                    self.toast(self.lang.tr("Settings saved", "設定已儲存"));
                }
            }
        }
        if let Some(copy) = copied
            && let Err(e) = copy.and_then(|text| {
                self.clipboard()
                    .and_then(|cb| cb.set_text(text))
                    .map_err(|_| l.tr("Clipboard write failed", "剪貼簿寫入失敗"))
            })
        {
            if let Some(s) = &mut self.settings {
                s.form.error = Some(e.into());
                self.dirty = true;
            } else {
                self.toast(e);
            }
        }
        Ok(())
    }
}
