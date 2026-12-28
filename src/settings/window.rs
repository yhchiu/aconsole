//! Standalone editor. No terminal, PTY or persisted terminal geometry.
use super::*;
use form::ClosePrompt;
use winit::{dpi::LogicalSize, event_loop::ControlFlow, keyboard::KeyCode};

pub fn run(
    el: EventLoop<()>,
    editor: Settings,
    wake: Wake,
    queued: Arc<AtomicBool>,
    server: instance::Server,
) {
    let mut host = Host::new(editor, wake, queued);
    host.editor
        .navigate(process::initial_target(), process::launcher());
    instance::listen(server, host.wake.clone(), host.focus_request.clone())
        .expect("settings listener");
    el.run_app(&mut host).unwrap();
    if host.saved && std::env::var_os(process::CHILD).is_some() {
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
    system: appearance::System,
    wake: Wake,
    queued: Arc<AtomicBool>,
    suspended: bool,
    occluded: bool,
    resize: bool,
    retry_gl: bool,
    first: bool,
    saved: bool,
    focus_request: Arc<instance::Pending>,
    #[cfg(target_os = "linux")]
    activation: wayland::Client,
}

impl Host {
    fn new(editor: Settings, wake: Wake, queued: Arc<AtomicBool>) -> Self {
        Self {
            watch: reload::Watch::new(&editor.path, &editor.c, wake.clone()).ok(),
            editor,
            wake,
            queued,
            window: None,
            gpu: None,
            signal: Arc::default(),
            recovery: Recovery::Ready,
            mods: Mods::empty(),
            held: input::Held::default(),
            system: Default::default(),
            suspended: false,
            occluded: false,
            resize: false,
            retry_gl: false,
            first: true,
            saved: false,
            focus_request: Arc::default(),
            #[cfg(target_os = "linux")]
            activation: Default::default(),
        }
    }

    fn set_prompt(&mut self, prompt: Option<ClosePrompt>) {
        if self.editor.form.close_prompt == prompt {
            return;
        }
        self.editor.form.close_prompt = prompt;
        self.editor.form.stop_recording();
        self.editor.dirty = true;
        // A held Escape that dismissed the prompt must not cancel the draft.
        self.held.clear();
        if self.recovery == Recovery::Ready
            && let Some(w) = &self.window
        {
            w.set_title(&self.title());
        }
    }

    fn request_close(&mut self, el: &ActiveEventLoop) {
        if self.editor.form.close_prompt.is_some() {
            // Closing the confirmation itself always keeps the draft.
            self.set_prompt(None);
        } else if self.editor.form.modified() {
            self.set_prompt(Some(ClosePrompt::Settings));
        } else {
            el.exit();
        }
    }

    fn handle_request(&mut self, el: &ActiveEventLoop) {
        if self.window.is_none() {
            return;
        }
        let _focus = match self.focus_request.take() {
            Some(instance::Request::Raise(focus)) => {
                if self.editor.navigate(focus.target, focus.terminal) {
                    self.editor.dirty = true;
                }
                if focus.terminal.is_some()
                    && self.editor.form.close_prompt == Some(ClosePrompt::TerminalClosed)
                {
                    self.set_prompt(None);
                }
                focus
            }
            Some(instance::Request::Closed) if !self.editor.form.modified() => return el.exit(),
            Some(instance::Request::Closed) => {
                self.set_prompt(Some(ClosePrompt::TerminalClosed));
                instance::Focus::default()
            }
            None => return,
        };
        let w = self.window.as_ref().unwrap();
        #[cfg(target_os = "linux")]
        if wayland::is_wayland(w) {
            self.activation.raise(w, _focus.token);
            return;
        }
        w.set_minimized(false);
        w.focus_window();
    }

    fn refresh_watch(&mut self, config: Option<Config>) {
        let s = &mut self.editor;
        if let Some(c) = config {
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

    fn reload_config(&mut self) {
        self.refresh_watch(Config::load(&self.editor.path).ok());
    }

    fn apply(&mut self) {
        if let Some(config) = self.editor.form.save(self.editor.lang) {
            // Replace the watcher after persist, discarding our own write
            // notification and tracking any newly selected keymap.
            self.refresh_watch(Some(config));
        }
    }

    /// Follow the desktop for this window's own colors and for the preview.
    fn follow_system(&mut self) {
        let s = &mut self.editor;
        let wanted = s.c.ui.theme == aconsole::scheme::SYSTEM || s.form.follows_system();
        if self.system.follow(wanted, &self.wake) {
            s.form.system_changed();
            s.dirty = true;
        }
    }

    fn title(&self) -> String {
        let label = if self.editor.form.close_prompt.is_some() {
            Form::prompt_title(self.editor.lang)
        } else {
            self.editor.lang.tr("Settings", "設定")
        };
        format!("aconsole — {label}")
    }

    fn fault(&mut self, fault: Fault) {
        let blocked = self.recovery.blocked();
        self.recovery.fail(fault);
        if self.recovery.blocked() {
            self.editor.reset_gpu();
            self.mods = Mods::empty();
            self.held.clear();
        }
        if matches!(fault, Fault::Device | Fault::Memory | Fault::Init) {
            self.retry_gl = recovery::retry_gl(
                blocked,
                fault,
                self.gpu.as_ref(),
                self.window.as_deref(),
                self.retry_gl,
            );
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
            let mut g =
                recovery::create_pixels(window, size, PhysicalSize::new(1, 1), self.retry_gl)
                    .map_err(|_| Fault::Init)?;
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
        if std::mem::take(&mut self.first) {
            process::report_frame();
        }
        Ok(action)
    }
}

impl ApplicationHandler for Host {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        self.suspended = false;
        if self.window.is_none() {
            appearance::report(el.system_theme());
            self.follow_system();
            let attrs = crate::icon::attributes()
                .with_title(self.title())
                .with_inner_size(LogicalSize::new(960., 620.));
            #[cfg(target_os = "linux")]
            let attrs = wayland::startup(el, attrs);
            let window = Arc::new(el.create_window(attrs).expect("settings window"));
            window.set_ime_allowed(true);
            self.window = Some(window);
        }
        self.handle_request(el);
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
        #[cfg(target_os = "linux")]
        {
            self.activation = Default::default();
        }
        self.window = None;
    }
    fn user_event(&mut self, el: &ActiveEventLoop, _: ()) {
        self.queued.store(false, Ordering::Release);
        self.handle_request(el);
        self.check_device();
    }
    fn window_event(&mut self, el: &ActiveEventLoop, _: WindowId, e: WindowEvent) {
        self.check_device();
        let w = self.window.as_ref().unwrap();
        match &e {
            WindowEvent::CloseRequested => return self.request_close(el),
            WindowEvent::Destroyed => return el.exit(),
            WindowEvent::RedrawRequested => {
                if self.drawable() && self.recovery.can_draw(Instant::now()) {
                    match self.redraw() {
                        Err(fault) => self.fault(fault),
                        Ok(Action::Reload) => self.reload_config(),
                        Ok(Action::Close) => self.request_close(el),
                        Ok(Action::Discard) => el.exit(),
                        Ok(Action::Continue) => self.set_prompt(None),
                        Ok(Action::Apply) => self.apply(),
                        Ok(Action::Save) => {
                            if self.editor.form.save(self.editor.lang).is_some() {
                                self.saved = true;
                                el.exit()
                            } else {
                                // Return to the draft so the validation or I/O error is visible.
                                self.set_prompt(None);
                            }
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
                self.editor.dirty |= self.editor.form.stop_recording();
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
                // Holding Escape to close a list must not go on to close the window.
                if event.repeat && event.physical_key == KeyCode::Escape {
                    return;
                }
                if !self
                    .held
                    .accept(event.physical_key, event.state.is_pressed(), event.repeat)
                {
                    return;
                }
                // Before anything else, since a shortcut may be one this window uses.
                if event.state.is_pressed() && self.editor.form.recording() {
                    if !event.repeat {
                        let (key, l) = (input::name(event.physical_key), self.editor.lang);
                        self.editor.form.record(&key, self.mods, l);
                        if !self.editor.form.recording() {
                            // Holding the keys must not also run them here.
                            self.held.clear();
                        }
                        self.editor.dirty = true;
                    }
                    return;
                }
            }
            _ if self.recovery.blocked() => return,
            WindowEvent::Ime(_) if !w.has_focus() => return,
            WindowEvent::ModifiersChanged(m) => self.mods = m.state(),
            WindowEvent::ThemeChanged(theme) => appearance::report(Some(*theme)),
            _ => (),
        }
        self.editor.event(w, &e, self.mods, w.has_focus());
    }
    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        let mut next = None;
        if self.watch.as_mut().is_some_and(|w| w.ready(&mut next)) {
            self.editor.form.external = true;
            self.reload_config();
        }
        self.follow_system();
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

#[test]
fn apply_discards_own_notification_and_keeps_watching_the_keymap() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.toml");
    let keys = dir.path().join("keys.toml");
    std::fs::write(&keys, "[keys]\nabout='F6'").unwrap();
    std::fs::write(&path, "[general]\nkeymap_file='keys.toml'").unwrap();
    let editor = Settings::new(path.clone(), Config::load(&path).unwrap(), Lang(false));
    let (tx, rx) = std::sync::mpsc::channel();
    let mut host = Host::new(
        editor,
        Arc::new(move || {
            let _ = tx.send(());
        }),
        Arc::default(),
    );
    host.editor.form.modify_for_test();
    host.apply();
    assert!(!host.saved && host.editor.lang.0 && host.editor.dirty);
    let watch = host.watch.as_mut().unwrap();
    let mut next = None;
    assert!(!watch.ready(&mut next) && next.is_none());

    // Ignore any queued wake from the old watcher. Only the replacement
    // should schedule a reload when the keymap subsequently changes.
    std::fs::write(&keys, "[keys]\nabout='F7'").unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    while next.is_none() {
        rx.recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .unwrap();
        assert!(!watch.ready(&mut next));
    }
    host.reload_config();
    assert_eq!(host.editor.c.bindings["f7"], "about");
}

#[cfg(all(test, target_os = "linux"))]
#[test]
#[ignore = "requires a dedicated X11 display"]
fn rebuild_editor_with_draft() {
    use winit::platform::x11::EventLoopBuilderExtX11;
    // The full ignored suite also runs terminal recovery. winit permits a
    // single event loop per process, just as in the shipped application.
    const ISOLATED: &str = "ACONSOLE_TEST_EDITOR_RECOVERY";
    if std::env::var_os(ISOLATED).is_none() {
        let name = std::thread::current().name().unwrap().to_owned();
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", &name, "--ignored"])
            .env(ISOLATED, "1")
            .status()
            .unwrap();
        assert!(status.success());
        return;
    }
    let el = EventLoop::builder()
        .with_x11()
        .with_any_thread(true)
        .build()
        .unwrap();
    #[allow(deprecated)]
    let window = el
        .create_window(Window::default_attributes().with_inner_size(PhysicalSize::new(800, 600)))
        .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("editor.toml");
    let editor = Settings::new(path.clone(), Config::safe(), Lang(false));
    let mut host = Host::new(editor, Arc::new(|| {}), Arc::default());
    host.window = Some(Arc::new(window));
    host.redraw().unwrap();
    host.editor.form.modify_for_test();
    let old = host.signal.clone();
    old.notify(false, &host.wake);
    host.check_device();
    assert!(host.editor.graphics.is_none() && host.gpu.is_none());
    assert_eq!(host.recovery, Recovery::Retrying);
    host.redraw().unwrap();
    old.notify(true, &host.wake);
    host.check_device();
    assert_eq!(host.recovery, Recovery::Ready);
    host.fault(Fault::Timeout);
    assert!(!host.recovery.can_draw(Instant::now()));
    host.fault(Fault::Timeout);
    assert_eq!(host.recovery, Recovery::Manual);
    assert!(host.editor.graphics.is_none());
    assert!(!host.recovery.retry(true));
    assert!(host.recovery.retry(false));
    host.redraw().unwrap();
    host.editor.form.assert_draft();
    assert!(!path.exists());
    assert_eq!(host.recovery, Recovery::Ready);
}
