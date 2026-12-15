use super::*;
use egui_wgpu::{Renderer, ScreenDescriptor};
use pixels::wgpu;

pub struct Settings {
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
        self.input
            .handle_platform_output(window, out.platform_output);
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
        result
    }
}

impl App {
    pub fn open_settings(&mut self) {
        self.focus(false);
        self.reset_input();
        self.drag = None;
        self.scrubbing = false;
        self.settings = Some(Box::new(Settings {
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
            WindowEvent::KeyboardInput { event: k, .. }
                if self.failed && input::name(k.physical_key) == "f5" =>
            {
                return false;
            }
            _ => {}
        }
        let window = self.window.as_ref().unwrap().clone();
        let s = self.settings.as_mut().unwrap();
        if let Some(gfx) = s.graphics.as_mut() {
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
        }
    }
    pub fn paint_settings(&mut self, window: &Window, g: &Pixels) -> Result<(), pixels::Error> {
        let s = self.settings.as_mut().unwrap();
        let gfx = s
            .graphics
            .get_or_insert_with(|| Graphics::new(window, g, &mut self.fonts));
        let raw = gfx.input.take_egui_input(window);
        let l = self.lang;
        let mut close = false;
        let out = gfx.input.egui_ctx().run(raw, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.heading(l.tr("Settings", "設定"));
                ui.label(self.path.display().to_string());
                ui.label(format!(
                    "{}    {}",
                    l.tr("Language", "介面語言"),
                    self.c.ui.language
                ));
                close = ui.button(l.tr("Close", "關閉")).clicked()
                    || ctx.input(|i| i.key_pressed(egui::Key::Escape));
            });
        });
        s.repaint =
            Instant::now().checked_add(out.viewport_output[&egui::ViewportId::ROOT].repaint_delay);
        let result = gfx.submit(window, g, out);
        if self.bench {
            println!("settings_frame");
        }
        if close {
            self.dismiss_settings();
        }
        result
    }
}
