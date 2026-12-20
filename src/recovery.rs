use super::*;
use pixels::wgpu::{self, SurfaceError};
use std::sync::atomic::AtomicU8;
use winit::window::Fullscreen;

// A broken surface cannot draw a retry prompt. Keep the native title visible
// through failed F5 attempts, then restore the latest preference on submission.
pub struct RecoveryFrame {
    fullscreen: Option<Fullscreen>,
}
impl RecoveryFrame {
    fn show(w: &Window) -> Self {
        let fullscreen = w.fullscreen();
        if fullscreen.is_some() {
            w.set_fullscreen(None);
        }
        w.set_decorations(true);
        Self { fullscreen }
    }

    pub fn restore(self, w: &Window, hide: bool) {
        if hide {
            w.set_decorations(false);
        }
        if self.fullscreen.is_some() {
            w.set_fullscreen(self.fullscreen);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fault {
    Timeout,
    Surface,
    Device,
    Memory,
    Init,
}

impl From<pixels::Error> for Fault {
    fn from(error: pixels::Error) -> Self {
        match error {
            pixels::Error::Surface(SurfaceError::Timeout) => Self::Timeout,
            pixels::Error::Surface(SurfaceError::Lost | SurfaceError::Outdated) => Self::Surface,
            pixels::Error::Surface(SurfaceError::OutOfMemory) => Self::Memory,
            _ => Self::Device,
        }
    }
}

impl Fault {
    pub fn title(self, l: Lang) -> String {
        let reason = match self {
            Self::Timeout => l.tr("Display timed out", "顯示逾時"),
            Self::Surface => l.tr("Display surface unavailable", "顯示表面無法使用"),
            Self::Device => l.tr("Graphics device lost", "繪圖裝置遺失"),
            Self::Memory => l.tr("Out of graphics memory", "繪圖記憶體不足"),
            Self::Init => l.tr("Display initialization failed", "顯示初始化失敗"),
        };
        format!(
            "aconsole — {reason} — {}",
            l.tr("Press F5 to retry", "按 F5 重試")
        )
    }
}

// Each device owns a separate signal, even if callbacks outlive its Pixels.
#[derive(Default)]
pub struct Signal(AtomicU8);
impl Signal {
    pub(super) fn notify(&self, memory: bool, wake: &Wake) {
        if self
            .0
            .fetch_max(if memory { 2 } else { 1 }, Ordering::Release)
            == 0
        {
            wake()
        }
    }
    pub fn listen(self: &Arc<Self>, device: &wgpu::Device, wake: Wake) {
        let (lost, notify) = (self.clone(), wake.clone());
        device.set_device_lost_callback(move |_, _| lost.notify(false, &notify));
        let errors = self.clone();
        device.on_uncaptured_error(Arc::new(move |error| {
            errors.notify(matches!(error, wgpu::Error::OutOfMemory { .. }), &wake)
        }));
    }
    pub fn pending(&self) -> Option<Fault> {
        match self.0.load(Ordering::Acquire) {
            0 => None,
            1 => Some(Fault::Device),
            _ => Some(Fault::Memory),
        }
    }
}

#[derive(Default, Debug, PartialEq)]
pub enum Recovery {
    #[default]
    Ready,
    Timeout(Instant),
    Retrying,
    Manual,
}
impl Recovery {
    pub fn blocked(&self) -> bool {
        matches!(self, Self::Retrying | Self::Manual)
    }
    pub fn can_draw(&self, now: Instant) -> bool {
        match self {
            Self::Manual => false,
            Self::Timeout(due) => now >= *due,
            _ => true,
        }
    }
    pub fn fail(&mut self, fault: Fault) {
        *self = match (&self, fault) {
            (_, Fault::Init | Fault::Memory) => Self::Manual,
            (Self::Ready, Fault::Timeout) => {
                Self::Timeout(Instant::now() + Duration::from_millis(50))
            }
            (Self::Ready, _) => Self::Retrying,
            _ => Self::Manual,
        }
    }
    pub fn retry(&mut self, repeat: bool) -> bool {
        if !repeat && *self == Self::Manual {
            *self = Self::Retrying;
            return true;
        }
        false
    }
}

pub fn create_pixels(
    window: &Arc<Window>,
    extent: PhysicalSize<u32>,
    buffer: PhysicalSize<u32>,
    retry_gl: bool,
) -> Result<Pixels<'static>, pixels::Error> {
    let create = || {
        pixels::PixelsBuilder::new(
            buffer.width,
            buffer.height,
            SurfaceTexture::new(extent.width, extent.height, window.clone()),
        )
    };
    if retry_gl {
        create()
            .wgpu_backend(wgpu::Backends::GL)
            .build()
            .or_else(|_| create().build())
    } else {
        create().build()
    }
}

// Repeated lavapipe creation grows executable mappings. Redirect only
// automatic X11 CPU retries. F5 after a failed retry uses the original path.
pub fn retry_gl(
    blocked: bool,
    fault: Fault,
    gpu: Option<&Pixels>,
    window: Option<&Window>,
    previous: bool,
) -> bool {
    #[cfg(target_os = "linux")]
    {
        !blocked
            && fault == Fault::Device
            && gpu.is_some_and(|g| {
                let info = g.adapter().get_info();
                native::retry_gl(info.backend, info.device_type, previous)
            })
            && window.is_some_and(|w| native::automatic_x11(w).is_some())
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (blocked, fault, gpu, window, previous);
        false
    }
}

impl App {
    pub fn display_available(&self) -> bool {
        !self.recovery.blocked() && self.signal.pending().is_none()
    }
    pub fn check_device(&mut self) {
        if let Some(fault) = self.signal.pending() {
            self.display_fault(fault);
        }
    }
    pub fn display_fault(&mut self, fault: Fault) {
        if let Some(seq) = &mut self.sequence {
            seq.cancel("redraw");
        }
        let blocked = self.recovery.blocked();
        self.recovery.fail(fault);
        if !blocked && self.recovery.blocked() {
            self.cancel_window_input();
            self.refresh_cursor();
        }
        // pixels already retried acquisition once. Reconfigure at the next
        // valid extent, preserving the device unless it is unusable.
        if matches!(fault, Fault::Device | Fault::Memory | Fault::Init) {
            self.retry_gl = retry_gl(
                blocked,
                fault,
                self.gpu.as_ref(),
                self.window.as_deref(),
                self.retry_gl,
            );
            self.signal = Arc::default();
            self.gpu = None;
        } else if fault == Fault::Surface {
            self.reconfigure = true;
            self.pending.get_or_insert(self.extent);
        }
        self.dirty = true;
        if self.recovery == Recovery::Manual
            && let Some(w) = &self.window
        {
            self.recovery_frame
                .get_or_insert_with(|| RecoveryFrame::show(w));
            w.set_title(&fault.title(self.lang))
        }
    }
}

#[test]
fn one_retry_until_submission() {
    for (error, expected) in [
        (SurfaceError::Timeout, Fault::Timeout),
        (SurfaceError::Lost, Fault::Surface),
        (SurfaceError::Outdated, Fault::Surface),
        (SurfaceError::OutOfMemory, Fault::Memory),
        (SurfaceError::Other, Fault::Device),
    ] {
        let fault = Fault::from(pixels::Error::Surface(error));
        assert_eq!(fault, expected);
        let mut policy = Recovery::Ready;
        policy.fail(fault);
        if fault == Fault::Timeout {
            assert!(!policy.blocked());
            assert!(!policy.can_draw(Instant::now()));
        }
        if fault != Fault::Memory {
            assert!(policy.can_draw(Instant::now() + Duration::from_secs(1)));
            policy.fail(fault);
        }
        for _ in 0..100 {
            assert!(!policy.can_draw(Instant::now() + Duration::from_secs(1)));
            assert!(!policy.retry(true));
        }
        assert!(policy.retry(false));
        assert!(!policy.retry(false));
        policy.fail(fault);
        assert_eq!(policy, Recovery::Manual);
    }
    let mut policy = Recovery::Ready;
    policy.fail(Fault::Init);
    assert_eq!(policy, Recovery::Manual);
    assert_ne!(
        Fault::Init.title(Lang(true)),
        Fault::Init.title(Lang(false))
    );
}

#[cfg(all(test, target_os = "linux"))]
#[test]
#[ignore = "requires an isolated X11 display with a compatible adapter"]
fn rebuild_with_live_sessions() {
    use winit::platform::x11::EventLoopBuilderExtX11;
    let el = EventLoop::builder()
        .with_x11()
        .with_any_thread(true)
        .build()
        .unwrap();
    #[allow(deprecated)]
    let w = el
        .create_window(Window::default_attributes().with_inner_size(PhysicalSize::new(800, 600)))
        .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::fixture(
        dir.path().join("test.toml"),
        r"stty -echo; seq 60; printf '\033]2;first\007'; read x; seq 61 120; printf '\033]2;done\007'; read x",
    );
    let first = app.active();
    let second = Tab::spawn(
        &app.c,
        app.size,
        app.wake.clone(),
        String::new(),
        first.command.clone(),
    );
    app.tabs.push(second);
    app.pending = Some(w.inner_size());
    app.window = Some(Arc::new(w));
    app.software = software::Software::Pixels;
    app.redraw();
    let ids = |a: &App| {
        a.tabs
            .iter()
            .map(|t| (t.id, t.io.as_ref().unwrap().pid))
            .collect::<Vec<_>>()
    };
    let original = ids(&app);
    app.pump_until(|a| a.tabs.iter().all(|t| t.title == "first"));
    app.scroll(10);
    app.tab().pass = true;
    assert!(app.gpu.is_some());
    let old = app.signal.clone();
    old.notify(false, &app.wake);
    old.notify(false, &app.wake);
    app.check_device();
    assert!(app.gpu.is_none());
    assert_eq!(app.recovery, Recovery::Retrying);
    for t in &app.tabs {
        assert!(t.io.as_ref().unwrap().input.push(b"\r"));
    }
    app.pump_until(|a| a.tabs.iter().all(|t| t.title == "done"));
    app.redraw();
    let current = app.signal.clone();
    assert!(!Arc::ptr_eq(&current, &old));
    old.notify(false, &app.wake);
    app.check_device();
    assert_eq!(app.recovery, Recovery::Ready);
    assert!(app.gpu.is_some() && Arc::ptr_eq(&app.signal, &current));
    assert_eq!(original, ids(&app));
    assert!(app.active().pass && app.active().screen.term.grid().display_offset() >= 10);
    assert!(!app.path.exists());
    for t in &mut app.tabs {
        let out = copy::tab(&mut t.screen, "plain", app.c.colors).unwrap();
        assert!(out.text.lines().eq((1..=120).map(|i| i.to_string())));
    }
    current.notify(false, &app.wake);
    app.check_device();
    assert!(app.tabs[1].io.as_ref().unwrap().input.push(b"\r"));
    app.pump_until(|a| a.tabs.len() == 1);
    assert_eq!(ids(&app), original[..1]);
    app.redraw();
    app.redraw();
    assert_eq!(app.recovery, Recovery::Ready);
    // Keep the same window and PTY while replacing real graphics objects.
    let mut retired = Vec::new();
    for cycle in 1..=100 {
        retired.push(Arc::downgrade(&app.signal));
        app.signal.notify(false, &app.wake);
        app.dispatch(WindowEvent::RedrawRequested);
        if cycle % 10 == 0 {
            assert_eq!(app.recovery, Recovery::Ready);
            assert!(app.gpu.is_some() && app.signal.pending().is_none());
            assert!(retired.iter().all(|s| s.upgrade().is_none()));
            assert_eq!(ids(&app), original[..1]);
            if app.bench {
                let count = |path| std::fs::read_dir(path).unwrap().count();
                let private: usize = std::fs::read_to_string("/proc/self/smaps_rollup")
                    .unwrap()
                    .lines()
                    .filter(|l| l.starts_with("Private_Clean:") || l.starts_with("Private_Dirty:"))
                    .map(|l| {
                        l.split_whitespace()
                            .nth(1)
                            .unwrap()
                            .parse::<usize>()
                            .unwrap()
                    })
                    .sum();
                println!(
                    "cycle {cycle} private_KiB {private} threads {} fds {} retired_live {} retry {} devices {}",
                    count("/proc/self/task"),
                    count("/proc/self/fd"),
                    retired.iter().filter(|s| s.strong_count() > 0).count(),
                    usize::from(app.recovery != Recovery::Ready),
                    usize::from(app.gpu.is_some()),
                );
            }
            retired.clear();
        }
    }
    // Inject a non-retryable callback and ensure output alone cannot
    // allocate another device before a fresh manual request.
    let mut config = app.c.clone();
    config.window.hide_title_bar = true;
    assert!(app.apply_config(config));
    let w = app.window.as_ref().unwrap().clone();
    assert!(!w.is_decorated());
    app.signal.notify(true, &app.wake);
    app.check_device();
    assert_eq!(app.recovery, Recovery::Manual);
    assert!(w.is_decorated());
    // winit's X11 title getter always returns an empty string.
    use x11rb::protocol::xproto::{AtomEnum, ConnectionExt};
    let (conn, _) = x11rb::connect(None).unwrap();
    let title = conn
        .get_property(
            false,
            u64::from(w.id()) as u32,
            AtomEnum::WM_NAME,
            AtomEnum::STRING,
            0,
            256,
        )
        .unwrap()
        .reply()
        .unwrap();
    assert_eq!(title.value, Fault::Memory.title(app.lang).as_bytes());
    // Reloading settings must not obscure the only available prompt.
    for hide in [false, true] {
        let mut config = app.c.clone();
        config.window.hide_title_bar = hide;
        assert!(app.apply_config(config));
        assert!(w.is_decorated());
    }
    for _ in 0..100 {
        app.dirty = true;
        app.dispatch(WindowEvent::RedrawRequested);
        assert!(app.gpu.is_none());
    }
    assert!(app.recovery.retry(false));
    assert!(w.is_decorated());
    app.dispatch(WindowEvent::RedrawRequested);
    assert_eq!(app.recovery, Recovery::Ready);
    assert!(!w.is_decorated());
    assert_eq!(ids(&app), original[..1]);
    assert!(app.gpu.is_some());
    app.close(true);
    app.dialog_key("right", "");
    app.dialog_key("enter", "");
    assert!(app.tabs.is_empty());
}
