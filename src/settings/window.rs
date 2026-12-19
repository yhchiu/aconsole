//! Standalone editor. No terminal, PTY or persisted terminal geometry.
use super::*;
use winit::{dpi::LogicalSize, event_loop::ControlFlow, keyboard::KeyCode};

pub fn run(el: EventLoop<()>, editor: Settings, wake: Wake, queued: Arc<AtomicBool>) {
    let mut host = Host::new(editor, wake, queued);
    el.run_app(&mut host).unwrap();
    if host.focus_request.is_some() && host.saved {
        std::process::exit(process::SAVED);
    }
}

struct Host {
    editor: Settings,
    watch: Option<reload::Watch>,
    window: Option<Arc<Window>>,
    gpu: Option<Pixels<'static>>,
    signal: Arc<Signal>,
    recovery: Recovery,
    mods: Mods,
    held: input::Held,
    wake: Wake,
    queued: Arc<AtomicBool>,
    suspended: bool,
    occluded: bool,
    resize: bool,
    first: bool,
    saved: bool,
    focus_request: Option<Arc<AtomicBool>>,
}

impl Host {
    fn new(editor: Settings, wake: Wake, queued: Arc<AtomicBool>) -> Self {
        Self {
            watch: reload::Watch::new(&editor.path, &editor.c, wake.clone()).ok(),
            editor,
            wake: wake.clone(),
            queued,
            window: None,
            gpu: None,
            signal: Arc::default(),
            recovery: Recovery::Ready,
            mods: Mods::empty(),
            held: input::Held::default(),
            suspended: false,
            occluded: false,
            resize: false,
            first: true,
            saved: false,
            focus_request: process::focus_requests(wake),
        }
    }

    fn refresh_watch(&mut self) {
        let s = &mut self.editor;
        if let Ok(c) = Config::load(&s.path) {
            s.lang = Lang::new(
                &c.ui.language,
                &sys_locale::get_locale().unwrap_or_default(),
            );
            s.c = c;
            if self.recovery == Recovery::Ready
                && let Some(w) = &self.window
            {
                w.set_title(&self.title());
            }
        }
        if let Ok(w) = reload::Watch::new(&self.editor.path, &self.editor.c, self.wake.clone()) {
            self.watch = Some(w);
        }
        self.editor.dirty = true;
    }

    fn title(&self) -> String {
        format!("aconsole — {}", self.editor.lang.tr("Settings", "設定"))
    }

    fn fault(&mut self, fault: Fault) {
        self.recovery.fail(fault);
        if self.recovery.blocked() {
            self.editor.reset_gpu();
            self.mods = Mods::empty();
            self.held.clear();
        }
        if matches!(fault, Fault::Device | Fault::Memory | Fault::Init) {
            self.signal = Arc::default();
            self.gpu = None;
        }
        self.resize = true;
        self.editor.dirty = true;
        if self.recovery == Recovery::Manual {
            self.window
                .as_ref()
                .unwrap()
                .set_title(&fault.title(self.editor.lang));
        }
    }

    fn check_device(&mut self) {
        if let Some(fault) = self.signal.pending() {
            self.fault(fault);
        }
    }

    fn drawable(&self) -> bool {
        !self.suspended
            && !self.occluded
            && self.window.as_ref().is_some_and(|w| {
                let size = w.inner_size();
                size.width > 0 && size.height > 0
            })
    }

    fn redraw(&mut self) -> Result<Action, Fault> {
        let window = self.window.as_ref().unwrap();
        let size = window.inner_size();
        if let Some(g) = &mut self.gpu {
            if self.resize {
                g.resize_surface(size.width, size.height)
                    .map_err(|_| Fault::Surface)?;
            }
        } else {
            // egui draws directly into the surface. No terminal-sized pixel buffer.
            let surface = SurfaceTexture::new(size.width, size.height, window.clone());
            let mut g = Pixels::new(1, 1, surface).map_err(|_| Fault::Init)?;
            g.enable_vsync(false);
            self.signal.listen(g.device(), self.wake.clone());
            self.gpu = Some(g);
        }
        self.resize = false;
        let result = self
            .editor
            .paint(window, self.gpu.as_ref().unwrap(), &self.signal);
        if let Some(fault) = self.signal.pending() {
            return Err(fault);
        }
        let action = result?;
        if self.recovery == Recovery::Retrying {
            window.set_title(&self.title());
        }
        self.recovery = Recovery::Ready;
        if std::mem::take(&mut self.first) && std::env::var_os(process::FRAME).is_some() {
            use std::io::Write;
            let _ = writeln!(std::io::stdout(), "settings_frame");
        }
        Ok(action)
    }
}

impl ApplicationHandler for Host {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        self.suspended = false;
        if self.window.is_none() {
            let attrs = Window::default_attributes()
                .with_title(self.title())
                .with_inner_size(LogicalSize::new(960., 620.));
            let window = Arc::new(el.create_window(attrs).expect("settings window"));
            window.set_ime_allowed(true);
            self.window = Some(window);
        }
        self.resize = true;
        self.editor.dirty = true;
    }
    fn suspended(&mut self, _: &ActiveEventLoop) {
        self.suspended = true;
    }
    fn exiting(&mut self, _: &ActiveEventLoop) {
        self.editor.reset_gpu();
        self.gpu = None;
        self.editor.clipboard = None;
        self.window = None;
    }
    fn user_event(&mut self, _: &ActiveEventLoop, _: ()) {
        self.queued.store(false, Ordering::Release);
        if let Some(w) = &self.window
            && self
                .focus_request
                .as_ref()
                .is_some_and(|r| r.swap(false, Ordering::AcqRel))
        {
            w.set_minimized(false);
            w.focus_window();
        }
        self.check_device();
    }
    fn window_event(&mut self, el: &ActiveEventLoop, _: WindowId, e: WindowEvent) {
        self.check_device();
        let w = self.window.as_ref().unwrap();
        match &e {
            WindowEvent::CloseRequested | WindowEvent::Destroyed => return el.exit(),
            WindowEvent::RedrawRequested => {
                if self.drawable() && self.recovery.can_draw(Instant::now()) {
                    match self.redraw() {
                        Err(fault) => self.fault(fault),
                        Ok(Action::Reload) => self.refresh_watch(),
                        Ok(Action::Cancel) => el.exit(),
                        Ok(Action::Save) if self.editor.form.save(self.editor.lang).is_some() => {
                            self.saved = true;
                            el.exit()
                        }
                        _ => (),
                    }
                }
                return;
            }
            WindowEvent::Occluded(occluded) => {
                self.occluded = *occluded;
                self.editor.dirty = true;
            }
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
                self.resize = true;
                self.editor.dirty = true;
            }
            WindowEvent::Focused(false) => {
                self.mods = Mods::empty();
                self.held.clear();
            }
            WindowEvent::KeyboardInput {
                event,
                is_synthetic,
                ..
            } => {
                if *is_synthetic || !w.has_focus() {
                    return;
                }
                if self.recovery.blocked() {
                    if event.state.is_pressed()
                        && event.physical_key == KeyCode::F5
                        && self.recovery.retry(event.repeat)
                    {
                        self.editor.dirty = true;
                    }
                    return;
                }
                if !self
                    .held
                    .accept(event.physical_key, event.state.is_pressed(), event.repeat)
                {
                    return;
                }
            }
            _ if self.recovery.blocked() => return,
            WindowEvent::Ime(_) if !w.has_focus() => return,
            WindowEvent::ModifiersChanged(m) => self.mods = m.state(),
            _ => (),
        }
        self.editor.event(w, &e, self.mods, w.has_focus());
    }
    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        let mut next = None;
        if self.watch.as_mut().is_some_and(|w| w.ready(&mut next)) {
            self.editor.form.external = true;
            self.refresh_watch();
        }
        if self.drawable() && self.recovery != Recovery::Manual {
            if let Recovery::Timeout(due) = self.recovery
                && due > Instant::now()
            {
                next = Some(next.map_or(due, |n| n.min(due)));
            } else {
                self.editor.tick(&mut next);
                if self.editor.dirty {
                    self.window.as_ref().unwrap().request_redraw();
                }
            }
        }
        el.set_control_flow(next.map_or(ControlFlow::Wait, ControlFlow::WaitUntil));
    }
}
