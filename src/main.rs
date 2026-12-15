use aconsole::{
    Size,
    config::{self, Config},
    history::{self, Budget},
    lang::Lang,
    pipe::next_id,
    session::{Session, Wake},
    terminal::{MIB, Screen},
};
use pixels::{Pixels, SurfaceTexture};
use portable_pty::CommandBuilder;
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};
use winit::{
    application::ApplicationHandler,
    dpi::PhysicalSize,
    event::WindowEvent,
    event_loop::{ActiveEventLoop, EventLoop},
    window::{Window, WindowId},
};
struct Tab {
    id: u64,
    screen: Screen,
    budget: Budget,
    io: Option<Session>,
    title: String,
    error: Option<String>,
}
impl Tab {
    fn start(c: &Config, size: Size, w: Wake) -> Self {
        let shell = aconsole::session::shell();
        let result = Session::start(CommandBuilder::new(&shell), size, w);
        let mut screen = Screen::new(
            size,
            c.scrollback.max_lines_per_tab,
            c.mouse.word_delimiters.clone(),
        );
        let mut budget = Budget::default();
        budget.sync(
            &mut screen,
            0,
            c.scrollback.max_mib_per_tab.saturating_mul(MIB),
            c.scrollback.max_lines_per_tab,
        );
        let error = result.as_ref().err().cloned();
        Self {
            id: next_id(),
            screen,
            budget,
            io: result.ok(),
            title: shell,
            error,
        }
    }
}
struct App {
    c: Config,
    lang: Lang,
    path: PathBuf,
    notice: String,
    tabs: Vec<Tab>,
    index: usize,
    size: Size,
    cell: (u32, u32),
    window: Option<Arc<Window>>,
    gpu: Option<Pixels<'static>>,
    extent: PhysicalSize<u32>,
    pending: Option<PhysicalSize<u32>>,
    wake: Wake,
    queued: Arc<AtomicBool>,
    tick: u64,
    dirty: bool,
    hidden: bool,
}
impl App {
    fn active(&self) -> &Tab {
        &self.tabs[self.index]
    }
    fn tab(&mut self) -> &mut Tab {
        &mut self.tabs[self.index]
    }
    fn pump(&mut self) {
        self.tick += 1;
        let h = &self.c.scrollback;
        let mut ended = Vec::new();
        for (i, t) in self.tabs.iter_mut().enumerate() {
            let Some(io) = &t.io else { continue };
            let bytes = io.output.take(if i == self.index { 32768 } else { 8192 });
            if !bytes.is_empty() {
                t.screen.feed(&bytes);
                let mut ev = std::mem::take(&mut *t.screen.events.0.borrow_mut());
                if let Some(s) = ev.title.take() {
                    t.title = history::title(&s);
                    self.dirty = true
                }
                if !ev.reply.is_empty() {
                    io.input.push(ev.reply.as_bytes());
                }
                t.budget.sync(
                    &mut t.screen,
                    self.tick,
                    h.max_mib_per_tab.saturating_mul(MIB),
                    h.max_lines_per_tab,
                );
                self.dirty |= i == self.index;
                if io.output.stats().0 != 0 {
                    (self.wake)()
                }
            }
            if let Some(exit) = io.status() {
                match exit {
                    Ok(0) => ended.push(t.id),
                    other => {
                        t.error = Some(match other {
                            Ok(n) => n.to_string(),
                            Err(e) => e,
                        });
                        t.io = None;
                        self.dirty = true;
                    }
                }
            }
        }
        history::shared(
            self.tabs
                .iter_mut()
                .map(|t| (&mut t.budget, &mut t.screen))
                .collect(),
            h.max_mib_total.saturating_mul(MIB),
        );
        self.tabs.retain(|t| !ended.contains(&t.id));
    }
    fn resize(&mut self) {
        let Some(ext) = self.pending.take() else {
            return;
        };
        self.extent = ext;
        if ext.width == 0 || ext.height == 0 {
            return;
        }
        let size = Size(
            (ext.width / self.cell.0).max(2) as usize,
            (ext.height / self.cell.1).max(1) as usize,
        );
        if size != self.size {
            self.size = size;
            for t in &mut self.tabs {
                t.screen.term.resize(size);
                if let Some(io) = &t.io {
                    io.resize(size)
                }
            }
        }
        if let Some(g) = &mut self.gpu {
            let _ = g.resize_surface(ext.width, ext.height);
            let _ = g.resize_buffer(ext.width, ext.height);
        }
    }
    fn redraw(&mut self) {
        self.dirty = false;
        self.resize();
        let ext = self.extent;
        if self.hidden || ext.width == 0 || ext.height == 0 {
            return;
        }
        let win = self.window.as_ref().unwrap().clone();
        let label = if let Some(e) = &self.active().error {
            self.lang.error(false, e)
        } else if !self.notice.is_empty() {
            self.notice.clone()
        } else {
            self.active().title.clone()
        };
        win.set_title(&format!("aconsole — {label}"));
        if self.gpu.is_none() {
            match Pixels::new(
                ext.width,
                ext.height,
                SurfaceTexture::new(ext.width, ext.height, win.clone()),
            ) {
                Ok(g) => self.gpu = Some(g),
                Err(e) => {
                    win.set_title(&e.to_string());
                    return;
                }
            }
        }
        let mut g = self.gpu.take().unwrap();
        self.paint(g.frame_mut());
        if g.render().is_ok() {
            self.gpu = Some(g)
        }
    }
    fn paint(&mut self, frame: &mut [u8]) {
        for p in frame.chunks_exact_mut(4) {
            p.copy_from_slice(&[19, 24, 32, 255]);
        }
        for item in self.active().screen.term.grid().display_iter() {
            if item.cell.c == ' ' {
                continue;
            }
            let x = item.point.column.0 * self.cell.0 as usize;
            let y = (item.point.line.0 + self.active().screen.term.grid().display_offset() as i32)
                as usize
                * self.cell.1 as usize;
            if let Some(px) = frame
                .get_mut((y * self.extent.width as usize + x) * 4..)
                .and_then(|r| r.get_mut(..4))
            {
                px.fill(255)
            }
        }
    }
}
impl ApplicationHandler<()> for App {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let ext = PhysicalSize::new(
            self.cell.0 * self.size.0 as u32,
            self.cell.1 * self.size.1 as u32,
        );
        let w = Arc::new(
            el.create_window(Window::default_attributes().with_inner_size(ext))
                .expect("window"),
        );
        self.pending = Some(w.inner_size());
        self.window = Some(w);
        self.dirty = true;
    }
    fn user_event(&mut self, _: &ActiveEventLoop, _: ()) {
        self.queued.store(false, Ordering::Release);
        self.pump();
    }
    fn window_event(&mut self, el: &ActiveEventLoop, _: WindowId, e: WindowEvent) {
        if self.tabs.is_empty() {
            el.exit();
            return;
        }
        match e {
            WindowEvent::CloseRequested => el.exit(),
            WindowEvent::Resized(s) => {
                self.pending = Some(s);
                self.dirty = true
            }
            WindowEvent::Occluded(b) => {
                self.hidden = b;
                self.dirty = !b
            }
            WindowEvent::RedrawRequested => self.redraw(),
            _ => (),
        }
    }
    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        if self.tabs.is_empty() {
            el.exit()
        } else if self.dirty
            && !self.hidden
            && let Some(w) = &self.window
        {
            w.request_redraw()
        }
    }
}
fn main() {
    let el = EventLoop::with_user_event().build().unwrap();
    let proxy = el.create_proxy();
    let queued = Arc::new(AtomicBool::new(false));
    let flag = queued.clone();
    let wake: Wake = Arc::new(move || {
        if !flag.swap(true, Ordering::AcqRel) {
            let _ = proxy.send_event(());
        }
    });
    let path = config::path();
    let result = Config::load(&path);
    let error = result.as_ref().err().cloned();
    let c = result.unwrap_or_else(|_| Config::safe());
    let lang = Lang::new(
        &c.ui.language,
        &sys_locale::get_locale().unwrap_or_default(),
    );
    let notice = error.map(|e| lang.error(true, &e)).unwrap_or_default();
    let size = Size(c.window.initial_columns, c.window.initial_rows);
    let tabs = vec![Tab::start(&c, size, wake.clone())];
    let mut app = App {
        c,
        lang,
        path,
        notice,
        tabs,
        index: 0,
        size,
        cell: (11, 24),
        window: None,
        gpu: None,
        extent: PhysicalSize::default(),
        pending: None,
        wake,
        queued,
        tick: 0,
        dirty: true,
        hidden: false,
    };
    if !app.notice.is_empty() {
        eprintln!("{} {}", app.path.display(), app.notice)
    }
    assert_ne!(app.tab().id, 0);
    el.run_app(&mut app).unwrap();
}
#[test]
fn latest_size() {
    let mut pending = None;
    for i in 0..1000 {
        pending = Some(PhysicalSize::new(i, i));
    }
    assert_eq!(pending.take().unwrap().width, 999);
    assert!(pending.is_none());
}
