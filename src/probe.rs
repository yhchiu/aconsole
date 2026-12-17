//! Separate diagnostic executable, never linked into the release build.
use super::*;
use pixels::wgpu;
use std::io::{Write, stdin, stdout};

pub fn run(mode: &str) {
    let mut probe = Footprint {
        mode: mode.into(),
        extent: PhysicalSize::new(1460, 1006),
    };
    match mode {
        "base" | "repeat" | "font" => {}
        "larger" => probe.extent = PhysicalSize::new(1510, 1100),
        _ => panic!("unknown probe"),
    }
    checkpoint("empty", 0, 0, 0, 0);
    EventLoop::new().unwrap().run_app(&mut probe).unwrap();
}

fn checkpoint(stage: &str, frame: usize, glyphs: usize, devices: usize, sessions: usize) {
    println!("point {stage} {frame} {glyphs} {devices} {sessions}");
    stdout().flush().unwrap();
    let mut reply = String::new();
    stdin().read_line(&mut reply).unwrap();
    assert_eq!(reply.trim(), "next");
}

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
        checkpoint("window", 0, 0, 0, 0);
        device();
        checkpoint("dropped", 0, 0, 0, 0);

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
        let wake: Wake = Arc::new(|| {});
        let mut command = portable_pty::CommandBuilder::new("powershell.exe");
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
        app.fonts = fonts;
        app.extent = size;
        app.gpu = Some(g);
        app.window = Some(window.clone());
        let start = Instant::now();
        while app.active().io.as_ref().unwrap().output.stats().0 == 0 {
            assert!(start.elapsed() < Duration::from_secs(10));
            std::thread::sleep(Duration::from_millis(10));
        }
        app.pump();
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
        drop(app);
        assert_eq!(Arc::strong_count(&window), 1);
        drop(window);
        checkpoint("released", 0, 0, 0, 0);
        el.exit();
    }
}
