//! Separate diagnostic executable, never linked into the release build.
use super::*;
#[cfg(windows)]
use pixels::wgpu;
use std::io::{Write, stdin, stdout};

pub fn run(mode: &str) {
    let mut probe = Footprint {
        mode: mode.into(),
        extent: PhysicalSize::new(1460, 1006),
    };
    #[cfg(all(windows, feature = "heap-probes"))]
    if mode == "reclaim-pty" {
        return reclaim::run(mode, None);
    }
    match mode {
        "rebuild-app" | "rebuild-minimal" => {
            probe.extent = PhysicalSize::new(800, 600);
            return EventLoop::new().unwrap().run_app(&mut probe).unwrap();
        }
        #[cfg(all(windows, feature = "heap-probes"))]
        "reclaim-blank" | "reclaim-shell" | "reclaim-grid" | "reclaim-paint" | "reclaim-long"
        | "reclaim-ime" | "reclaim-noime" => {
            return EventLoop::new().unwrap().run_app(&mut probe).unwrap();
        }
        #[cfg(windows)]
        "native" | "legacy" | "pixels" | "gl" | "vulkan" => {
            return EventLoop::new().unwrap().run_app(&mut probe).unwrap();
        }
        "base" | "repeat" | "font" => {}
        "larger" => probe.extent = PhysicalSize::new(1510, 1100),
        _ => panic!("unknown probe"),
    }
    checkpoint("empty", 0, 0, 0, 0);
    EventLoop::new().unwrap().run_app(&mut probe).unwrap();
}

fn checkpoint(stage: &str, frame: usize, glyphs: usize, devices: usize, sessions: usize) {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    {
        // SAFETY: glibc copies the allocator counters into a value. No
        // allocation pointers are read or transferred to the observer.
        let info = unsafe { libc::mallinfo2() };
        println!("heap {} {} {}", info.uordblks, info.fordblks, info.hblkhd);
    }
    println!("point {stage} {frame} {glyphs} {devices} {sessions}");
    stdout().flush().unwrap();
    let mut reply = String::new();
    stdin().read_line(&mut reply).unwrap();
    assert_eq!(reply.trim(), "next");
}

#[cfg(windows)]
fn device() {
    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
        backends: wgpu::Backends::DX12,
        ..Default::default()
    });
    let adapter = pollster::block_on(instance.request_adapter(&Default::default())).unwrap();
    let info = adapter.get_info();
    println!("adapter {:?} {:?}", info.backend, info.device_type);
    let pair = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        required_limits: adapter.limits(),
        ..Default::default()
    }))
    .unwrap();
    let live = instance
        .generate_report()
        .unwrap()
        .hub
        .devices
        .num_kept_from_user;
    checkpoint("device", 0, 0, live, 0);
    drop(pair);
}

struct Footprint {
    mode: String,
    extent: PhysicalSize<u32>,
}

impl ApplicationHandler for Footprint {
    fn window_event(&mut self, _: &ActiveEventLoop, _: WindowId, _: WindowEvent) {}

    fn resumed(&mut self, el: &ActiveEventLoop) {
        let size = self.extent;
        let window = Arc::new(
            el.create_window(Window::default_attributes().with_inner_size(size))
                .unwrap(),
        );
        assert_eq!(window.inner_size(), size);
        assert_eq!(window.scale_factor(), 1.0);
        if self.mode.starts_with("rebuild-") {
            self.rebuild(window);
            el.exit();
            return;
        }
        #[cfg(all(windows, feature = "heap-probes"))]
        if self.mode.starts_with("reclaim-") {
            reclaim::run(&self.mode, Some(window));
            el.exit();
            return;
        }
        #[cfg(windows)]
        if matches!(
            self.mode.as_str(),
            "native" | "legacy" | "pixels" | "gl" | "vulkan"
        ) {
            startup(&self.mode, size, window);
            el.exit();
            return;
        }
        checkpoint("window", 0, 0, 0, 0);
        #[cfg(windows)]
        {
            device();
            checkpoint("dropped", 0, 0, 0, 0);
        }

        let mut g = Pixels::new(
            size.width,
            size.height,
            SurfaceTexture::new(size.width, size.height, window.clone()),
        )
        .unwrap();
        let info = g.adapter().get_info();
        println!("adapter {:?} {:?}", info.backend, info.device_type);
        g.enable_vsync(false);
        g.render().unwrap();
        let bytes = g.frame().len();
        checkpoint("blank", bytes, 0, 1, 0);

        let mut c = Config::safe();
        c.window.initial_columns = 120;
        c.window.initial_rows = 40;
        c.font.size = if self.mode == "font" { 12.0 } else { 14.0 };
        let (cw, ch) = metrics(&c.font, 1.);
        let mut fonts = Fonts::default();
        Canvas {
            buf: g.frame_mut(),
            bgra: false,
            width: size.width,
            height: size.height,
            cw,
            ch,
            dpi: 1.,
            fonts: &mut fonts,
            font: &c.font,
            lang: Lang::new(
                &c.ui.language,
                &sys_locale::get_locale().unwrap_or_default(),
            ),
        }
        .text(0, 0, "0123456789 ABCDEF 中", [255; 3]);
        g.render().unwrap();
        checkpoint("font", bytes, fonts.used, 1, 0);
        let logical = Size(120, 40);
        let screen = Screen::new(
            logical,
            c.scrollback.max_lines_per_tab,
            c.mouse.word_delimiters.clone(),
        );
        checkpoint("terminal", bytes, fonts.used, 1, 0);
        drop(screen);
        let mut app = session(c, size, window.clone());
        app.fonts = fonts;
        app.gpu = Some(g);
        for stage in ["pty", "settings", "closed"] {
            match stage {
                "settings" => app.open_settings(),
                "closed" => assert!(app.settings_event(&WindowEvent::CloseRequested)),
                _ => {}
            }
            app.redraw();
            assert_eq!(app.settings.is_some(), stage == "settings");
            assert_eq!(app.recovery, Recovery::Ready);
            assert_eq!(app.size, logical);
            let sessions = app.tabs.iter().filter(|t| t.io.is_some()).count();
            checkpoint(
                stage,
                app.gpu.as_ref().unwrap().frame().len(),
                app.fonts.used,
                1,
                sessions,
            );
        }
        #[cfg(all(target_os = "linux", target_env = "gnu"))]
        {
            // SAFETY: only the diagnostic process asks glibc to return
            // free pages. No application allocator settings are changed.
            unsafe { libc::malloc_trim(0) };
            checkpoint("trim", bytes, app.fonts.used, 1, 1);
        }
        drop(app);
        assert_eq!(Arc::strong_count(&window), 1);
        drop(window);
        checkpoint("released", 0, 0, 0, 0);
        el.exit();
    }
}

fn session(c: Config, size: PhysicalSize<u32>, window: Arc<Window>) -> App {
    let logical = Size(c.window.initial_columns, c.window.initial_rows);
    let wake: Wake = Arc::new(|| {});
    #[cfg(not(windows))]
    let command = {
        let mut cmd = portable_pty::CommandBuilder::new("/bin/sh");
        cmd.args(["-c", "printf READY; read -r line"]);
        cmd
    };
    #[cfg(windows)]
    let mut command = portable_pty::CommandBuilder::new("powershell.exe");
    #[cfg(windows)]
    command.args([
        "-NoProfile",
        "-Command",
        "[Console]::Write('READY'); [Console]::ReadLine()",
    ]);
    let first = Tab::spawn(&c, logical, wake.clone(), String::new(), command);
    assert!(first.io.is_some());
    let mut app = App::new(
        c,
        "probe.toml".into(),
        Lang(false),
        first,
        wake,
        Arc::default(),
    );
    app.bench = false;
    app.sequence = None;
    app.extent = size;
    app.window = Some(window);
    let start = Instant::now();
    while app.active().io.as_ref().unwrap().output.stats().0 == 0 {
        assert!(start.elapsed() < Duration::from_secs(10));
        std::thread::sleep(Duration::from_millis(10));
    }
    app.pump();
    app
}

#[cfg(windows)]
fn startup(mode: &str, size: PhysicalSize<u32>, window: Arc<Window>) {
    let mut c = Config::safe();
    c.window.initial_columns = 120;
    c.window.initial_rows = 40;
    let mut app = session(c, size, window.clone());
    let pid = app.active().io.as_ref().unwrap().pid.unwrap();
    let start = Instant::now();
    if mode == "legacy" {
        let g = Pixels::new(
            size.width,
            size.height,
            SurfaceTexture::new(size.width, size.height, window.clone()),
        )
        .unwrap();
        let info = g.adapter().get_info();
        assert_eq!(info.backend, wgpu::Backend::Dx12);
        assert_eq!(info.device_type, wgpu::DeviceType::Cpu);
        drop(g);
        app.software = software::Software::Canvas(Vec::new(), native::Presenter);
    } else if mode != "native" {
        app.software = software::Software::Pixels;
    }
    app.redraw();
    let first = start.elapsed().as_micros();
    let retry = |app: &mut App| {
        let key = winit::keyboard::KeyCode::F5.into();
        app.accept_key(key, true, true);
        assert_eq!(app.recovery, Recovery::Manual);
        app.accept_key(key, true, false);
        assert_eq!(app.recovery, Recovery::Retrying);
        app.redraw();
    };
    if app.recovery == Recovery::Manual {
        assert!(matches!(mode, "gl" | "vulkan"));
        retry(&mut app);
        assert_eq!(app.recovery, Recovery::Manual);
        assert_eq!(app.active().io.as_ref().unwrap().pid, Some(pid));
        println!("unavailable");
        return;
    }
    assert_eq!(app.recovery, Recovery::Ready);
    if let Some(g) = &app.gpu {
        let info = g.adapter().get_info();
        println!("adapter {:?} {:?}", info.backend, info.device_type);
    } else {
        assert!(matches!(app.software, software::Software::Canvas(..)));
        println!("adapter Gdi Cpu");
    }
    println!("first {first}");
    checkpoint("initial", 0, 0, 0, 1);
    for _ in 0..4 {
        for action in ["zoom_in", "zoom_out", "zoom_reset"] {
            app.act(action);
            app.redraw();
            assert_eq!(app.recovery, Recovery::Ready);
        }
    }
    app.open_settings();
    app.redraw();
    assert!(app.gpu.is_some());
    checkpoint("open", 0, 0, 1, 1);
    let old = app.signal.clone();
    app.display_fault(Fault::Device);
    app.redraw();
    assert!(!Arc::ptr_eq(&app.signal, &old));
    assert!(app.settings.is_some());
    assert_eq!(app.recovery, Recovery::Ready);
    assert!(app.settings_event(&WindowEvent::CloseRequested));
    app.redraw();
    assert_eq!(app.recovery, Recovery::Ready);
    checkpoint("close", 0, 0, 1, 1);
    app.display_fault(Fault::Init);
    retry(&mut app);
    assert_eq!(app.recovery, Recovery::Ready);
    assert_eq!(app.active().io.as_ref().unwrap().pid, Some(pid));
}

impl Footprint {
    fn rebuild(&self, window: Arc<Window>) {
        let size = self.extent;
        let mut app = (self.mode == "rebuild-app").then(|| {
            let mut app = session(Config::safe(), size, window.clone());
            #[cfg(any(windows, target_os = "linux"))]
            {
                app.software = software::Software::Pixels;
            }
            app.pending = Some(size);
            app.redraw();
            app.open_settings();
            app.redraw();
            assert!(app.settings_event(&WindowEvent::CloseRequested));
            app.redraw();
            assert_eq!(app.recovery, Recovery::Ready);
            app
        });
        let mut old = Vec::with_capacity(10);
        let mut adapter = None;
        for cycle in 1..=500 {
            let mut minimal;
            let g = if let Some(app) = &mut app {
                old.push(Arc::downgrade(&app.signal));
                app.signal.notify(false, &app.wake);
                app.dispatch(WindowEvent::RedrawRequested);
                assert_eq!(app.recovery, Recovery::Ready);
                app.gpu.as_ref().unwrap()
            } else {
                minimal = Pixels::new(
                    size.width,
                    size.height,
                    SurfaceTexture::new(size.width, size.height, window.clone()),
                )
                .unwrap();
                minimal.enable_vsync(false);
                minimal.render().unwrap();
                &minimal
            };
            let info = g.adapter().get_info();
            if let Some(previous) = adapter {
                assert_eq!(previous, (info.backend, info.device_type));
            } else {
                println!("adapter {:?} {:?}", info.backend, info.device_type);
                adapter = Some((info.backend, info.device_type));
            }
            if cycle % 10 == 0 {
                let live = old.iter().filter(|s| s.strong_count() > 0).count();
                let allocations = g
                    .device()
                    .generate_allocator_report()
                    .map(|report| (report.allocations.len(), report.total_allocated_bytes));
                let (count, bytes) = allocations.unwrap_or_default();
                let retries = app.as_ref().map_or(0, |a| {
                    usize::from(a.recovery != Recovery::Ready || a.signal.pending().is_some())
                });
                let sessions = app.as_ref().map_or(0, |a| {
                    a.tabs
                        .iter()
                        .filter(|t| t.io.as_ref().is_some_and(|s| s.status().is_none()))
                        .count()
                });
                println!(
                    "rebuild {cycle} {live} {retries} {sessions} {} {} {count} {bytes}",
                    Arc::strong_count(&window),
                    usize::from(allocations.is_some())
                );
                #[cfg(not(any(
                    all(windows, feature = "heap-probes"),
                    all(target_os = "linux", target_env = "gnu")
                )))]
                let heap = (0usize, 0usize, 0usize);
                #[cfg(all(target_os = "linux", target_env = "gnu"))]
                let heap = {
                    // SAFETY: a read-only snapshot of glibc counters.
                    let counters = unsafe { libc::mallinfo2() };
                    (counters.uordblks, counters.fordblks, counters.hblkhd)
                };
                #[cfg(all(windows, feature = "heap-probes"))]
                let heap = {
                    let (used, committed) = reclaim::heap(false);
                    (used, committed, 0)
                };
                println!("heap {} {} {}", heap.0, heap.1, heap.2);
                stdout().flush().unwrap();
                let mut reply = String::new();
                stdin().read_line(&mut reply).unwrap();
                assert_eq!(reply.trim(), "next");
                assert_eq!(
                    (live, retries, sessions),
                    (0, 0, usize::from(app.is_some()))
                );
                old.clear();
            }
        }
        drop(app);
        assert_eq!(Arc::strong_count(&window), 1);
    }
}
